type Drafts={picker:object|null;painting:boolean;sampling:boolean};
type Retire={picker:()=>void;painting:()=>void;sampling:()=>void};

/** An unfinished picker belongs to the outgoing controls, regardless of how
 * it started. Retiring it must never publish geometry or change selection. */
export function retireWorkspaceInteractionDraft(drafts:Drafts,retire:Retire){
  if(drafts.picker)retire.picker();
  if(drafts.painting)retire.painting();
  if(drafts.sampling)retire.sampling();
}

/** A browser dblclick can span a mode change even if an individual old
 * pointerup was rejected. Group edit requires two current ordinary picks. */
export function createWorkspaceGroupClickSeries<T = never>(){
  let owner=-1;
  let count=0;
  let pair:readonly [T|undefined,T|undefined]=[undefined,undefined];
  return {
    record(generation:number,receipt?:T){
      pair=[owner===generation&&count?pair[1]:undefined,receipt];
      count=owner===generation?Math.min(count+1,2):1;
      owner=generation;
    },
    receipts:()=>pair,
    consume(generation:number){
      if(owner!==generation||count!==2)return false;
      count=0;
      return true;
    },
    retire(){count=0;pair=[undefined,undefined];},
  };
}
