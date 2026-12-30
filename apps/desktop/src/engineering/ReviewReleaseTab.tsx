import {invoke as nativeInvoke} from "@tauri-apps/api/core";
import {useRef,useState} from "react";
import type {EngineeringTabProps} from "./engineeringTypes";
import {makeEngineeringStageBridge,type Manifest,type Profession} from "./stageBridge";

type Hash=string;
type RefInput={profession:Profession;projectId:string;nativeId:string};
type Node={sha256:Hash;profession:Profession;dependencies:Hash[];missing:Hash[];ready:boolean};
type Conflict={id:string;kind:string;[key:string]:unknown};
type Preview={schema:string;baseManifestSha256:Hash;ready:boolean;dependencyDag:Node[];mergeOrder:Hash[];conflicts:Conflict[];referenceReviews:unknown[];spatial:unknown[]};
export type PreviewReceipt={baseVersionSha256:Hash;headSha256:Hash;previewSha256:Hash;preview:Preview};
type WorkingPreview={baseManifestSha256:Hash;previewSha256:Hash;preview:Preview};
type Version={schema:string;parentVersionSha256:Hash|null;bundleSha256:Hash;professionManifestSha256:Hash;manifest:Manifest;review:unknown;programReports:Record<Profession,Hash|null>};
type Publication={headSha256:Hash;versionSha256:Hash;version:Version};
type Release={releaseSha256:Hash;release:{number:string;versionSha256:Hash;bundleSha256:Hash;professionManifestSha256:Hash;versionChain:Hash[];minutesChain:Hash[];programReports:Record<Profession,Hash|null>;spatialClearanceSha256:Hash;assets:{profession:Profession;kind:string;archiveSha256:Hash;byteLength:number;verificationSha256:Hash}[]}};
type NativeCommit={commitSha256:Hash;baseManifestSha256:Hash;commit:{profession:Profession;projectId:string;dependencies:Hash[];references:RefInput[];changes:unknown[]}};
type Disposition=""|"approved"|"rejected"|"deferred";
type Correction={repreviewSha256:Hash;excludedCommits:Hash[]};
export type Vote={disposition:Disposition;actor:string;reason:string;timestampUtc:string;correction?:Correction};
type Subject={kind:"commit";sha256:Hash}|{kind:"conflict";id:string};
type MergeResult={gate:{ready:boolean;blockers:unknown[];approvedCommits:Hash[];excludedCommits:Hash[]};publication:Publication|null};
const professions:Profession[]=["planning","architecture","landscape","construction"];
const blankVote:Vote={disposition:"",actor:"",reason:"",timestampUtc:""};
const hash=(v:unknown):v is Hash=>typeof v==="string"&&/^[a-f0-9]{64}$/.test(v);
const uuid=(v:unknown):v is string=>typeof v==="string"&&/^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/.test(v);
const unique=(s:string)=>Array.from(new Set(s.trim().split(/[\s,]+/).filter(Boolean))).sort();
const eqIds=(a:readonly string[],b:readonly string[])=>JSON.stringify([...a].sort())===JSON.stringify([...b].sort());
const subjectKey=(s:Subject)=>s.kind==="commit"?`commit:${s.sha256}`:`conflict:${s.id}`;
function validPreview(p:Preview,ids:string[]){
  return p?.schema==="tomo.discipline-merge-preview/1"&&hash(p.baseManifestSha256)&&typeof p.ready==="boolean"&&
    Array.isArray(p.dependencyDag)&&eqIds(p.dependencyDag.map(n=>n.sha256),ids)&&Array.isArray(p.conflicts)&&
    Array.isArray(p.mergeOrder)&&Array.isArray(p.referenceReviews)&&Array.isArray(p.spatial);
}
function validPublication(p:Publication,id:string){
  return hash(p?.headSha256)&&hash(p?.versionSha256)&&p.version?.schema==="tomo.review-version/1"&&
    p.version.manifest?.bundleId===id&&hash(p.version.professionManifestSha256)&&hash(p.version.bundleSha256)&&p.version.manifest.sections.length===4;
}
function validRelease(r:Release,number:string){
  return hash(r?.releaseSha256)&&r.release?.number.toLowerCase()===number.toLowerCase()&&hash(r.release.versionSha256)&&
    hash(r.release.bundleSha256)&&hash(r.release.professionManifestSha256)&&Array.isArray(r.release.assets)&&r.release.assets.length===12&&
    Array.isArray(r.release.versionChain)&&Array.isArray(r.release.minutesChain)&&hash(r.release.spatialClearanceSha256);
}
/** Author only explicit, fully populated votes against the actual pinned
 * original and independently re-previewed approved packets. The native
 * engine still rechecks every dependency, conflict and source byte. */
export function buildReviewMinutes(original:PreviewReceipt,selected:PreviewReceipt,expectedHead:string,
    candidateIds:readonly string[],votes:Readonly<Record<string,Vote>>,meetingId:string){
  if(!meetingId.trim()||!hash(expectedHead)||original.headSha256!==expectedHead||selected.headSha256!==expectedHead||
    original.baseVersionSha256!==selected.baseVersionSha256||!hash(original.previewSha256)||!hash(selected.previewSha256)||
    !validPreview(original.preview,[...candidateIds]))return undefined;
  const subjects:Subject[]=[...original.preview.dependencyDag.map(n=>({kind:"commit" as const,sha256:n.sha256})),
    ...original.preview.conflicts.map(c=>({kind:"conflict" as const,id:c.id}))];
  if(!subjects.length||subjects.some(s=>{const v=votes[subjectKey(s)];return !v?.disposition||!v.actor.trim()||!v.reason.trim()||!v.timestampUtc.trim();}))
    return undefined;
  const approved=subjects.filter((s):s is Extract<Subject,{kind:"commit"}>=>s.kind==="commit"&&votes[subjectKey(s)].disposition==="approved").map(s=>s.sha256);
  const excluded=candidateIds.filter(id=>!approved.includes(id));
  if(!validPreview(selected.preview,approved)||original.preview.baseManifestSha256!==selected.preview.baseManifestSha256)return undefined;
  const correctionValid=(v:Vote)=>v.correction?.repreviewSha256===selected.previewSha256&&eqIds(v.correction.excludedCommits,excluded);
  if(subjects.some(s=>s.kind==="conflict"&&votes[subjectKey(s)].disposition==="approved"&&!correctionValid(votes[subjectKey(s)])))return undefined;
  return {schema:"tomo.review-meeting-minutes/1",id:meetingId.trim(),previewSha256:original.previewSha256,
    decisions:subjects.map(subject=>{const v=votes[subjectKey(subject)];return {subject,disposition:v.disposition,
      actor:v.actor.trim(),reason:v.reason.trim(),timestampUtc:v.timestampUtc.trim(),
      ...(sensibleCorrection(subject,v)?{correction:v.correction}:{})};})};
  function sensibleCorrection(subject:Subject,v:Vote){return subject.kind==="conflict"&&correctionValid(v);}
}
function PreviewPanel({preview,t}:{preview:Preview;t:(zh:string,en:string)=>string}){
  return <div className="engineering-card">
    <p role="status">{preview.ready?t("原生预览：可合并","Native preview: ready"):t("原生预览：存在阻塞","Native preview: blocked")}</p>
    <h4>{t("依赖关系","Dependency DAG")}</h4>
    <ul>{preview.dependencyDag.map(n=><li key={n.sha256}>{n.profession} <code>{n.sha256}</code> · {n.ready?t("就绪","Ready"):t("阻塞","Blocked")}
      {!!n.dependencies.length&&<div>{t("依赖","Depends on")}: {n.dependencies.join(", ")}</div>}
      {!!n.missing.length&&<div role="alert">{t("缺少依赖","Missing dependencies")}: {n.missing.join(", ")}</div>}
    </li>)}</ul>
    <h4>{t("实际冲突","Actual conflicts")} ({preview.conflicts.length})</h4>
    {preview.conflicts.map(c=><details key={c.id}><summary>{c.kind} · <code>{c.id}</code></summary><pre>{JSON.stringify(c,null,2)}</pre></details>)}
    <details><summary>{t("跨专业引用与原生空间证明","Cross-profession references and native spatial proofs")}</summary>
      <pre>{JSON.stringify({referenceReviews:preview.referenceReviews,spatial:preview.spatial},null,2)}</pre></details>
    <details><summary>{t("原生合并顺序","Native merge order")}</summary><pre>{JSON.stringify(preview.mergeOrder,null,2)}</pre></details>
  </div>;
}
export function ReviewReleaseTab(props:EngineeringTabProps){
  const call=props.invoke??nativeInvoke;
  const t=(zh:string,en:string)=>props.language.startsWith("zh")?zh:en;
  const reviewId=props.manifest?.bundleId??"";
  const identity=useRef(reviewId);identity.current=reviewId;
  const lock=useRef(false);
  const [busy,setBusy]=useState(false),[error,setError]=useState("");
  const [head,setHead]=useState<{id:string;value:Publication}>();
  const [profession,setProfession]=useState<Profession>("architecture");
  const [candidateText,setCandidateText]=useState("");
  const [depsText,setDepsText]=useState("");
  const [refs,setRefs]=useState<RefInput[]>([]);
  const [commit,setCommit]=useState<NativeCommit>();
  const [working,setWorking]=useState<{id:string;ids:Hash[];receipt:WorkingPreview}>();
  const [original,setOriginal]=useState<{id:string;ids:Hash[];receipt:PreviewReceipt}>();
  const [selected,setSelected]=useState<{ids:Hash[];receipt:PreviewReceipt}>();
  const [votes,setVotes]=useState<Record<string,Vote>>({});
  const [minutesId,setMinutesId]=useState("");
  const [confirmPublish,setConfirmPublish]=useState(false);
  const [gate,setGate]=useState<MergeResult["gate"]>();
  const [releaseNumber,setReleaseNumber]=useState("");
  const [versionText,setVersionText]=useState("");
  const [release,setRelease]=useState<{id:string;receipt:Release;verified:boolean}>();
  const [confirmIssue,setConfirmIssue]=useState(false);
  const [rollbackVersion,setRollbackVersion]=useState("");
  const [confirmRollback,setConfirmRollback]=useState(false);
  const h=head?.id===reviewId?head.value:undefined;
  const ids=unique(candidateText);
  const candidatesValid=ids.every(hash);
  const currentScope=props.current();
  const branch=currentScope?.ready&&!!currentScope.bridge?.getStage()?.branchOnly&&currentScope.bridge.mode!=="releaseCheckout";
  const freshOriginal=!!(original&&h&&original.id===reviewId&&original.receipt.headSha256===h.headSha256&&
    eqIds(original.ids,ids)&&candidatesValid);
  const subjects:Subject[]=freshOriginal&&original?[...original.receipt.preview.dependencyDag.map(n=>({kind:"commit" as const,sha256:n.sha256})),
    ...original.receipt.preview.conflicts.map(c=>({kind:"conflict" as const,id:c.id}))]:[];
  const approved=subjects.filter((s):s is Extract<Subject,{kind:"commit"}>=>s.kind==="commit"&&votes[subjectKey(s)]?.disposition==="approved").map(s=>s.sha256).sort();
  const excluded=original?.ids.filter(id=>!approved.includes(id)).sort()??[];
  const decisionsComplete=subjects.length>0&&subjects.every(s=>{const v=votes[subjectKey(s)];return !!v?.disposition&&!!v.actor.trim()&&!!v.reason.trim()&&!!v.timestampUtc.trim();});
  const commitVotesReady=subjects.filter(s=>s.kind==="commit").every(s=>!!votes[subjectKey(s)]?.disposition);
  const freshSelected=!!(freshOriginal&&selected&&h&&selected.receipt.headSha256===h.headSha256&&eqIds(selected.ids,approved));
  const correctionsReady=subjects.filter(s=>s.kind==="conflict").every(s=>{
    const v=votes[subjectKey(s)];
    if(v?.disposition!=="approved")return true;
    return !!(freshSelected&&selected&&v.correction?.repreviewSha256===selected.receipt.previewSha256&&eqIds(v.correction.excludedCommits,excluded));
  });
  const clearReview=()=>{setOriginal(undefined);setSelected(undefined);setVotes({});setConfirmPublish(false);};
  const execute=async(task:()=>Promise<void>)=>{
    if(lock.current)return;
    lock.current=true;setBusy(true);setError("");
    try{await task();}catch(e){setError(String(e));}finally{lock.current=false;setBusy(false);}
  };
  const still=(id:string)=>{if(identity.current!==id)throw Error(t("工程上下文已变化。","The project context changed."));};
  const acceptHead=(id:string,r:Publication)=>{
    still(id);if(!validPublication(r,id))throw Error(t("原生主线回执无效。","Invalid native publication receipt."));
    setHead({id,value:r});clearReview();setConfirmRollback(false);
  };
  const inspect=()=>execute(async()=>{
    if(!uuid(reviewId))throw Error(t("请先检查实际专业工程。","Inspect an actual profession bundle first."));
    const r=await call<Publication>("project_library_review_inspect_head_v1",{reviewId});
    acceptHead(reviewId,r);
  });
  const initialize=()=>execute(async()=>{
    if(!uuid(reviewId)||!hash(props.manifestSha256))throw Error(t("请重新检查当前专业清单。","Refresh the working profession manifest."));
    const r=await call<Publication>("project_library_review_initialize_v1",{bundleId:reviewId,expectedManifestSha256:props.manifestSha256});
    acceptHead(reviewId,r);
  });
  const openReviewBranch=()=>execute(async()=>{
    if(!h)throw Error(t("请先读取主线。","Read the review HEAD first."));
    const source=makeEngineeringStageBridge({mode:"reviewBranch",manifest:h.version.manifest,profession,
      headSha256:h.headSha256,versionSha256:h.versionSha256,manifestSha256:h.version.professionManifestSha256},call);
    await props.openStage(source);
  });
  const issueCommit=()=>execute(async()=>{
    const scope=props.current();
    if(!scope?.ready||!scope.bridge?.getStage()?.branchOnly||scope.bridge.mode==="releaseCheckout")throw Error(t("当前不是已绑定的私有专业分支。","Open a bound private discipline branch."));
    const dep=unique(depsText);
    if(!dep.every(hash)||refs.some(r=>!uuid(r.projectId)||!r.nativeId.trim()))throw Error(t("提交依赖或稳定引用格式无效。","Invalid dependency hash or stable reference."));
    const r=await scope.bridge.issue({expectedRevision:scope.revision,dependencies:dep,references:refs.map(r=>({...r,nativeId:r.nativeId.trim()}))},props.saveStage) as NativeCommit;
    if(!hash(r?.commitSha256)||!hash(r?.baseManifestSha256)||!Array.isArray(r.commit?.changes))throw Error(t("原生提交回执无效。","Invalid native commit receipt."));
    setCommit(r);
  });
  const workingPreview=()=>execute(async()=>{
    if(!uuid(reviewId)||!hash(props.manifestSha256)||!candidatesValid)throw Error(t("当前清单或候选 SHA 无效。","Invalid manifest or candidate SHA."));
    const r=await call<WorkingPreview>("project_library_discipline_preview_merge_v1",{bundleId:reviewId,expectedManifestSha256:props.manifestSha256,candidateIds:ids});
    still(reviewId);
    if(!hash(r.previewSha256)||r.baseManifestSha256!==props.manifestSha256||!validPreview(r.preview,ids))throw Error(t("工作清单预览回执无效。","Invalid working-baseline preview."));
    setWorking({id:reviewId,ids,receipt:r});
  });
  const readNativePreview=async(chosen:Hash[])=>{
    if(!h)throw Error(t("请先读取主线。","Read the review HEAD first."));
    const r=await call<PreviewReceipt>("project_library_review_preview_v1",{reviewId,expectedHeadSha256:h.headSha256,candidateIds:chosen});
    still(reviewId);
    if(r.headSha256!==h.headSha256||r.baseVersionSha256!==h.versionSha256||!hash(r.previewSha256)||
      !validPreview(r.preview,chosen)||r.preview.baseManifestSha256!==h.version.professionManifestSha256)
      throw Error(t("原生预览回执未与主线及候选集合对应。","Native preview does not match the pinned HEAD and candidate set."));
    return r;
  };
  const fullPreview=()=>execute(async()=>{
    if(!candidatesValid)throw Error(t("候选提交必须使用完整 SHA-256。","Use complete candidate SHA-256 IDs."));
    const receipt=await readNativePreview(ids);
    setOriginal({id:reviewId,ids,receipt});setVotes({});setSelected(undefined);setConfirmPublish(false);setGate(undefined);
  });
  const subsetPreview=()=>execute(async()=>{
    if(!freshOriginal||!commitVotesReady)throw Error(t("请逐项决定候选提交后重新预览。","Record each candidate disposition before re-preview."));
    setSelected(undefined);setConfirmPublish(false);
    setSelected({ids:approved,receipt:await readNativePreview(approved)});
  });
  const updateVote=(s:Subject,patch:Partial<Vote>)=>{const k=subjectKey(s);setVotes(v=>({...v,[k]:{...(v[k]??blankVote),...patch}}));setConfirmPublish(false);};
  const submit=()=>execute(async()=>{
    if(!h||!original||!selected||!freshSelected||!decisionsComplete||!correctionsReady||!minutesId.trim()||!confirmPublish)
      throw Error(t("请完成逐项会议决议及批准子集的原生复核。","Complete the meeting decisions and native approved-subset re-preview."));
    const minutes=buildReviewMinutes(original.receipt,selected.receipt,h.headSha256,original.ids,votes,minutesId);
    if(!minutes)throw Error(t("会议记录与实际预览不一致。","Meeting minutes do not match the exact previews."));
    const result=await call<MergeResult>("project_library_review_merge_v1",{reviewId,expectedHeadSha256:h.headSha256,candidateIds:original.ids,minutes});
    still(reviewId);
    if(typeof result.gate?.ready!=="boolean"||!Array.isArray(result.gate.blockers))throw Error(t("原生合并门禁回执无效。","Invalid native merge-gate receipt."));
    setGate(result.gate);setConfirmPublish(false);
    if(result.gate.ready&&result.publication){acceptHead(reviewId,result.publication);}
    else if(result.gate.ready||result.publication)throw Error(t("原生门禁与发布回执不一致。","The native gate and publication receipt disagree."));
  });
  const issueRelease=()=>execute(async()=>{
    if(!uuid(reviewId)||!hash(versionText.trim())||!releaseNumber.trim()||!confirmIssue)throw Error(t("请明确指定并确认实际版本与发行编号。","Confirm the explicit native version and release number."));
    const r=await call<Release>("project_library_review_issue_release_v1",{reviewId,releaseNumber:releaseNumber.trim(),versionSha256:versionText.trim()});
    still(reviewId);if(!validRelease(r,releaseNumber.trim())||r.release.versionSha256!==versionText.trim())throw Error(t("施工发行回执无效。","Invalid construction release receipt."));
    setRelease({id:reviewId,receipt:r,verified:false});setConfirmIssue(false);
  });
  const verifyRelease=()=>execute(async()=>{
    if(!uuid(reviewId)||!releaseNumber.trim())throw Error(t("请输入发行编号。","Enter a release number."));
    setRelease(previous=>previous?{...previous,verified:false}:previous);
    const r=await call<Release>("project_library_review_verify_release_v1",{reviewId,releaseNumber:releaseNumber.trim()});
    still(reviewId);if(!validRelease(r,releaseNumber.trim()))throw Error(t("历史发行验证回执无效。","Invalid historical release verification receipt."));
    setRelease({id:reviewId,receipt:r,verified:true});
  });
  const checkout=()=>execute(async()=>{
    if(!release?.verified||release.id!==reviewId||release.receipt.release.number.toLowerCase()!==releaseNumber.trim().toLowerCase())
      throw Error(t("请先独立验证该发行。","Verify the specific release before checkout."));
    const identityManifest=h?.version.manifest??props.manifest;
    if(!identityManifest||identityManifest.bundleId!==reviewId)throw Error(t("缺少已检查的工程身份。","Missing inspected project identity."));
    const {receipt:r}=release;
    await props.openStage(makeEngineeringStageBridge({mode:"releaseCheckout",manifest:identityManifest,profession,releaseNumber:r.release.number,
      releaseSha256:r.releaseSha256,versionSha256:r.release.versionSha256,manifestSha256:r.release.professionManifestSha256},call));
  });
  const rollback=()=>execute(async()=>{
    if(!h||!hash(rollbackVersion.trim())||!confirmRollback)throw Error(t("请明确确认旧版本及当前主线。","Explicitly confirm the historical version and current HEAD."));
    const r=await call<Publication>("project_library_review_rollback_v1",{reviewId,expectedHeadSha256:h.headSha256,versionSha256:rollbackVersion.trim()});
    if(r.versionSha256!==rollbackVersion.trim())throw Error(t("回退目标回执不一致。","Rollback receipt does not match the target version."));
    acceptHead(reviewId,r);
  });
  const activeRelease=release?.id===reviewId?release:undefined;
  return <section className="engineering-tab" aria-label={t("协同审查与施工发行","Collaboration review and release")}>
    <h3>{t("协同审查与施工发行","Collaboration review and release")}</h3>
    <p>{t("专业工程 ID","Bundle identity")}: <code>{reviewId||t("未选择","Not selected")}</code></p>
    {error&&<p role="alert">{error}</p>}
    <fieldset disabled={busy||!uuid(reviewId)}>
      <legend>{t("不可变审查主线","Immutable review mainline")}</legend>
      <button type="button" onClick={()=>void inspect()}>{t("读取实际主线","Inspect HEAD")}</button>
      <button type="button" disabled={!hash(props.manifestSha256)} onClick={()=>void initialize()}>{t("明确冻结当前工作清单","Initialize from inspected working bundle")}</button>
      {h&&<div>{t("主线 HEAD","HEAD")}: <code>{h.headSha256}</code><br/>{t("版本","Version")}: <code>{h.versionSha256}</code><br/>{t("清单","Manifest")}: <code>{h.version.professionManifestSha256}</code></div>}
      <label>{t("专业","Profession")} <select aria-label={t("专业","Profession")} value={profession} onChange={e=>setProfession(e.target.value as Profession)}>{professions.map(p=><option key={p}>{p}</option>)}</select></label>
      <button type="button" disabled={!h} onClick={()=>void openReviewBranch()}>{t("打开主线私有编辑分支","Open private branch from HEAD")}</button>
    </fieldset>
    <fieldset disabled={busy||!branch}>
      <legend>{t("显式发行专业提交","Explicit discipline commit")}</legend>
      <label>{t("前置提交 SHA（分行）","Prerequisite commit SHAs (one per line)")}<textarea value={depsText} onChange={e=>setDepsText(e.target.value)}/></label>
      {refs.map((r,i)=><div key={i} className="engineering-row">
        <label>{t("专业","Profession")}<select value={r.profession} onChange={e=>setRefs(v=>v.map((x,j)=>j===i?{...x,profession:e.target.value as Profession}:x))}>{professions.map(p=><option key={p}>{p}</option>)}</select></label>
        <label>{t("实际项目 UUID","Actual project UUID")}<input value={r.projectId} onChange={e=>setRefs(v=>v.map((x,j)=>j===i?{...x,projectId:e.target.value}:x))}/></label>
        <label>{t("稳定实体 ID","Stable native ID")}<input value={r.nativeId} onChange={e=>setRefs(v=>v.map((x,j)=>j===i?{...x,nativeId:e.target.value}:x))}/></label>
        <button type="button" onClick={()=>setRefs(v=>v.filter((_,j)=>j!==i))}>{t("删除引用","Remove")}</button>
      </div>)}
      <button type="button" onClick={()=>setRefs(v=>[...v,{profession:"architecture",projectId:"",nativeId:""}])}>{t("添加跨专业引用","Add reference")}</button>
      <button type="button" onClick={()=>void issueCommit()}>{t("明确发行当前分支提交","Issue current private branch commit")}</button>
    </fieldset>
    {commit&&<div className="engineering-card"><p>{t("实际提交 SHA","Actual commit SHA")}: <code>{commit.commitSha256}</code></p>
      <details><summary>{t("提交变更","Commit changes")}</summary><pre>{JSON.stringify(commit.commit,null,2)}</pre></details>
      <button type="button" disabled={busy} onClick={()=>setCandidateText(s=>unique(s+"\n"+commit.commitSha256).join("\n"))}>{t("加入候选","Add candidate")}</button></div>}
    <fieldset disabled={busy||!uuid(reviewId)}>
      <legend>{t("只读候选预览","Read-only candidate previews")}</legend>
      <label>{t("明确候选提交 SHA（分行）","Explicit candidate commit SHAs")}<textarea aria-label={t("明确候选提交 SHA（分行）","Explicit candidate commit SHAs")} value={candidateText} onChange={e=>{setCandidateText(e.target.value);setConfirmPublish(false);}}/></label>
      <button type="button" disabled={!candidatesValid||!hash(props.manifestSha256)} onClick={()=>void workingPreview()}>{t("检查工作清单合并预览","Preview working bundle")}</button>
      <button type="button" disabled={!h||!candidatesValid} onClick={()=>void fullPreview()}>{t("读取审查主线候选原生预览","Read pinned review preview")}</button>
    </fieldset>
    {working?.id===reviewId&&<div>{t("工作清单只读预览","Working preview only")} <code>{working.receipt.previewSha256}</code>{(working.receipt.baseManifestSha256!==props.manifestSha256||!eqIds(working.ids,ids))&&<p role="alert">{t("工作预览已过期。","Working preview is stale.")}</p>}<PreviewPanel preview={working.receipt.preview} t={t}/></div>}
    {original&&<div><h4>{t("会议原始预览","Original meeting preview")} <code>{original.receipt.previewSha256}</code></h4>
      {!freshOriginal&&<p role="alert">{t("候选或主线已变，请重新预览。","Candidate set or HEAD changed; re-preview.")}</p>}
      <PreviewPanel preview={original.receipt.preview} t={t}/>
    </div>}
    {freshOriginal&&<fieldset disabled={busy}><legend>{t("逐项会议决议","Meeting decisions")}</legend>
      <label>{t("会议 ID","Meeting ID")}<input aria-label={t("会议 ID","Meeting ID")} value={minutesId} onChange={e=>{setMinutesId(e.target.value);setConfirmPublish(false);}}/></label>
      {subjects.map(s=>{const k=subjectKey(s),v=votes[k]??blankVote;return <article className="engineering-card" key={k}>
        <h5><code>{k}</code></h5>
        <label>{t("决议","Disposition")}<select aria-label={t("决议","Disposition")} value={v.disposition} onChange={e=>updateVote(s,{disposition:e.target.value as Disposition,correction:undefined})}>
          <option value="">{t("未决","Undecided")}</option><option value="approved">{t("批准","Approved")}</option><option value="rejected">{t("拒绝","Rejected")}</option><option value="deferred">{t("延期","Deferred")}</option>
        </select></label>
        <label>{t("决议人","Decision author")}<input aria-label={t("决议人","Decision author")} value={v.actor} onChange={e=>updateVote(s,{actor:e.target.value})}/></label>
        <label>{t("文字依据","Decision basis")}<textarea aria-label={t("文字依据","Decision basis")} value={v.reason} onChange={e=>updateVote(s,{reason:e.target.value})}/></label>
        <label>{t("时间（UTC ISO-8601）","Timestamp (UTC ISO-8601)")}<input aria-label={t("时间（UTC ISO-8601）","Timestamp (UTC ISO-8601)")} value={v.timestampUtc} placeholder="2026-12-30T00:00:00Z" onChange={e=>updateVote(s,{timestampUtc:e.target.value})}/></label>
        <button type="button" onClick={()=>updateVote(s,{timestampUtc:new Date().toISOString()})}>{t("记录当前 UTC","Record current UTC")}</button>
        {s.kind==="conflict"&&<><button type="button" disabled={!freshSelected} onClick={()=>{if(selected&&freshSelected)updateVote(s,{correction:{repreviewSha256:selected.receipt.previewSha256,excludedCommits:excluded}});}}>{t("绑定实际批准子集复核证据","Bind exact approved-subset re-preview")}</button>
          {v.correction&&<p>{freshSelected&&selected&&v.correction.repreviewSha256===selected.receipt.previewSha256?t("已绑定实际证据","Evidence bound"):t("证据已过期","Stale evidence")}: <code>{v.correction.repreviewSha256}</code></p>}</>}
      </article>;})}
      <button type="button" disabled={!commitVotesReady} onClick={()=>void subsetPreview()}>{t("实际重新预览已批准提交","Re-preview approved subset")}</button>
      {selected&&<div><p>{t("批准子集回执 SHA","Approved subset preview SHA")}: <code>{selected.receipt.previewSha256}</code></p>
        {!freshSelected&&<p role="alert">{t("批准子集已变，请重新预览。","Approved subset changed; re-preview.")}</p>}
        <PreviewPanel preview={selected.receipt.preview} t={t}/></div>}
      <label><input type="checkbox" checked={confirmPublish} onChange={e=>setConfirmPublish(e.target.checked)}/>{t("我明确提交这些逐项决议，原生门禁通过才合入主线。","I submit these explicit decisions; only the native gate may publish.")}</label>
      <button type="button" disabled={!freshSelected||!decisionsComplete||!correctionsReady||!minutesId.trim()||!confirmPublish} onClick={()=>void submit()}>{t("提交原生门禁并合入获批提交","Submit native gate and publish approvals")}</button>
    </fieldset>}
    {gate&&<section role="status"><h4>{gate.ready?t("原生门禁通过","Native gate ready"):t("原生门禁拒绝；未发布","Native gate refused; no publication")}</h4><pre>{JSON.stringify(gate,null,2)}</pre></section>}
    <fieldset disabled={busy||!uuid(reviewId)}><legend>{t("不可变施工发行与历史冷回溯","Immutable construction releases")}</legend>
      <label>{t("原生版本 SHA","Native version SHA")}<input aria-label={t("原生版本 SHA","Native version SHA")} value={versionText} onChange={e=>{setVersionText(e.target.value);setConfirmIssue(false);}}/></label>
      <button type="button" disabled={!h} onClick={()=>{if(h)setVersionText(h.versionSha256);setConfirmIssue(false);}}>{t("选择当前主线版本","Select current published version")}</button>
      <label>{t("发行编号","Release number")}<input aria-label={t("发行编号","Release number")} value={releaseNumber} onChange={e=>{setReleaseNumber(e.target.value);setConfirmIssue(false);}}/></label>
      <label><input type="checkbox" checked={confirmIssue} onChange={e=>setConfirmIssue(e.target.checked)}/>{t("确认签发此明确版本与编号","Confirm issuance of this exact version and number")}</label>
      <button type="button" disabled={!hash(versionText.trim())||!releaseNumber.trim()||!confirmIssue} onClick={()=>void issueRelease()}>{t("签发施工版本","Issue construction release")}</button>
      <button type="button" disabled={!releaseNumber.trim()} onClick={()=>void verifyRelease()}>{t("独立冷验证发行","Verify frozen release")}</button>
      {activeRelease&&<div><p>{activeRelease.verified?t("已由原生冷验证","Native cold verification complete"):t("已签发；可显式冷验证","Issued; explicit verification available")}<br/>{t("发行 SHA","Release SHA")}: <code>{activeRelease.receipt.releaseSha256}</code></p>
        <details><summary>{t("四专业、三格式及完整历史","Four professions, three formats and complete history")}</summary><pre>{JSON.stringify(activeRelease.receipt.release,null,2)}</pre></details>
        <button type="button" disabled={!activeRelease.verified||activeRelease.receipt.release.number.toLowerCase()!==releaseNumber.trim().toLowerCase()} onClick={()=>void checkout()}>{t("冷打开所选专业历史副本","Open verified historical profession copy")}</button>
      </div>}
    </fieldset>
    <fieldset disabled={busy||!h}><legend>{t("显式回退主线（不删除历史）","Explicit mainline rollback (preserve history)")}</legend>
      <label>{t("已发布的目标版本 SHA","Previously published target version SHA")}<input aria-label={t("已发布的目标版本 SHA","Previously published target version SHA")} value={rollbackVersion} onChange={e=>{setRollbackVersion(e.target.value);setConfirmRollback(false);}}/></label>
      <label><input type="checkbox" checked={confirmRollback} onChange={e=>setConfirmRollback(e.target.checked)}/>{t("我确认将当前明确 HEAD 回退至此已发布版本，保留完整历史。","I confirm rollback of the pinned HEAD to this published version, preserving history.")}</label>
      <button type="button" disabled={!hash(rollbackVersion.trim())||!confirmRollback} onClick={()=>void rollback()}>{t("明确执行原生回退","Execute explicit native rollback")}</button>
    </fieldset>
  </section>;
}
