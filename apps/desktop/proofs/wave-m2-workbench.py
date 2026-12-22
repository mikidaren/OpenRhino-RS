"""Physical Rhino M2 palette/command/pointer and Undo proof on the actual production app.
First run wave-m2-parity.py with TOMO_M2_EVIDENCE pointing at the same output directory.
"""
import json,math,os,re,runpy,sys
from pathlib import Path
from playwright.sync_api import expect,sync_playwright

H=Path(__file__).resolve().parent
m=runpy.run_path(str(H/'wave-m2-parity.py'))
observer=runpy.run_path(str(H/'exact-interactions.py'))['OBSERVE']+r"""
proof.world=p=>{
 const [,v]=[...proof.frames].find(([,v])=>v.canvas.isConnected)||[];
 if(!v)return;
 const {camera,canvas,vp}=v,n=camera.position.clone().set(...p).project(camera),r=canvas.getBoundingClientRect();
 return [r.left+(vp.x+(n.x+1)*vp.w/2)*r.width/canvas.width,r.bottom-(vp.y+(n.y+1)*vp.h/2)*r.height/canvas.height];
};
proof.draws=new WeakMap();
const watched=new WeakSet();
window.__THREE_DEVTOOLS__.addEventListener('observe',e=>{
 const renderer=e.detail;
 if(!renderer.isWebGLRenderer)return;
 const original=renderer.render.bind(renderer);
 renderer.render=(scene,camera)=>{
   const g=scene.getObjectByName('exact-native-batch-preview');
   g?.traverse(o=>{
     if(watched.has(o)||!(o.isMesh||o.isLine||o.isPoints))return;
     watched.add(o);
     const after=o.onAfterRender;
     o.onAfterRender=function(r,...rest){
       if(!r.getRenderTarget()&&r.domElement.closest('.viewport3d')){
         const submitted=proof.draws.get(g)||new WeakSet();submitted.add(o);proof.draws.set(g,submitted);
       }
       return after.call(this,r,...rest);
     };
   });
   return original(scene,camera);
 };
});
// The same ID can be reused on successive hover updates. Compare the actual
// submitted renderer buffers/transforms with *this* preview read, not an old ghost.
proof.paintedRows=rows=>[...proof.frames].some(([s,{canvas}])=>{
 const g=s.getObjectByName('exact-native-batch-preview');
 if(!canvas.isConnected||!g?.visible||!proof.draws.get(g)||rows.length!==g.children.length)return false;
 const attr=(a,vs)=>a?.count===vs.length&&vs.every((v,i)=>v.every((x,j)=>a.array[3*i+j]===Math.fround(x)));
 return rows.every(({entityId:id,display:d})=>{
   const o=g.getObjectByName('preview-'+d.kind+':'+id);
   if(!o||!proof.draws.get(g).has(d.kind==='body'?o.children.find(c=>c.isMesh):o))return false;
   if(d.kind==='point')return ['x','y','z'].every(k=>o.position[k]===d.point[k]);
   const {origin,x_axis:x,y_axis:y,normal:z}=d.placement,expected=[x.x,x.y,x.z,0,y.x,y.y,y.z,0,z.x,z.y,z.z,0,origin.x,origin.y,origin.z,1];
   if(!expected.every((v,i)=>o.matrix.elements[i]===v))return false;
   const geo=d.kind==='curve'?o.geometry:o.children.find(c=>c.isMesh)?.geometry;
   return attr(geo?.getAttribute('position'),d.positions)&&(d.kind!=='body'||
     (geo.index?.count===d.indices.length&&d.indices.every((x,i)=>geo.index.array[i]===x)));
 });
});
"""
SLOTS={'Edge':('surface-creation',1,3),'Split':('surface-tools',4,2),'Sphere':('solid-creation',1,4),
 'Merge':('solid-tools',2,2),'FilletCorners':('curve-tools',5,2),'CloseCrv':('curve-tools',4,5),
 'Divide':('curve-tools',6,3),'WireCut':('solid-tools',2,7)}
class Live:
    def __init__(self,browser,url):
        self.p=page=browser.new_page(viewport=dict(width=1600,height=950),locale='en-US',accept_downloads=True)
        self.errors=[];page.on('pageerror',lambda e:self.errors.append(str(e)))
        page.set_default_timeout(int(os.getenv('TOMO_PROOF_TIMEOUT','30000')))
        page.add_init_script(observer);page.goto(url,wait_until='domcontentloaded')
        self.cmd=page.locator('.command-bar__input');self.canvas=page.locator('.viewport3d canvas').first
        self.log=page.locator('.command-bar__log-text').last
        self.canvas.wait_for();self.wait('()=>!!proof.world([0,0,0])')
    def wait(self,fn,arg=None):return self.p.wait_for_function(fn,arg=arg).json_value()
    def issue(self,text):
        if self.cmd.evaluate('e=>e.readOnly'):
            self.cmd.focus();self.cmd.evaluate("""(e,t)=>{e.select();let d=new DataTransfer();d.setData('text/plain',t);
               e.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""",text)
            expect(self.cmd).to_have_value(text)
        else:self.cmd.fill(text)
        self.cmd.press('Enter')
    def xy(self,v):return self.p.evaluate('v=>proof.world(v)',v)
    def click(self,v):self.p.mouse.click(*self.xy(v))
    def mark(self):return self.p.evaluate('proof.calls.length')
    def read(self,rev):
        return self.wait("""r=>proof.calls.findLast(c=>c.request.op==='read'&&!c.request.previewLease&&!c.request.entityId
          &&c.reply.ok&&c.reply.revision===r)""",rev)['reply']['result']
    def committed(self,start,kind):
        row=self.wait("""([m,k])=>proof.calls.slice(m).find(c=>c.request.op==='execute'&&c.request.command?.type===k)""",[start,kind])
        assert row['reply']['ok'],row;return row
    def inspect_ghost(self,start,rev,n,sources=None):
        self.wait("""([m,r,n,ns])=>proof.calls.slice(m).some(c=>{
          if(c.request.op!=='read'||!c.request.previewLease||!c.reply.ok||c.reply.revision!==r||c.reply.result?.views?.length!==n)return false;
          if(ns!==null&&!proof.calls.slice(m).some(j=>j.request.command?.type==='preview'&&j.request.command.edit?.boundaries?.length===ns&&
            j.reply?.result?.reply?.output?.lease?.generation===c.request.previewLease.generation))return false;
          return proof.paintedRows(c.reply.result.views);})""",[start,rev,n,sources])
        assert not self.p.evaluate("""([m,r])=>proof.calls.slice(m).some(c=>c.reply.ok&&c.reply.revision>r)""",[start,rev])
    def open(self,fixture,template):
        data={**template,**fixture}
        self.p.locator('input[type=file][accept*=".3dm"]').set_input_files({'name':'m2-proof.tomo3d.json',
           'mimeType':'application/json','buffer':json.dumps(data).encode()})
        self.wait("()=>proof.calls.some(c=>c.request.op==='stage_open'&&c.reply.ok)")
        expect(self.p.locator('.command-bar__log-text').filter(has_text=re.compile(r'Opened project .*m2-proof'))).to_be_visible()
    def slot(self,name):
        group,row,col=SLOTS['Edge' if name.startswith('Edge') else name]
        self.p.locator(f'[data-slot-id="{group}"] .rhino-left-palette__corner').click()
        b=self.p.locator(f'[data-flyout-group="{group}"] [data-item-id="{group}-{row}-{col}"] button.rhino-left-palette__action')
        expect(b).to_be_enabled();b.click()
    def enter(self):self.canvas.focus();self.p.keyboard.press('Enter')
    def dump(self):
        print('logs',self.p.locator('.command-bar__log-text').all_text_contents()[-12:],
              'tail',self.p.evaluate("proof.calls.slice(-10).map(c=>[c.request.op,c.request.command?.type,c.reply.revision,c.reply.ok,c.reply.error?.code])"),flush=True)
def main():
    out=Path(os.environ['TOMO_M2_EVIDENCE']);fixtures=json.loads((out/'m2-fixtures.json').read_text())
    dist=Path(os.getenv('TOMO_M2_DIST',str(H.parent/'dist')))
    names=sys.argv[1:] or m['NAMES']
    with m['bridge']['server'](dist) as url,sync_playwright() as pw:
        b=pw.chromium.launch(executable_path=os.environ['CHROMIUM_PATH'],args=['--use-angle=swiftshader','--enable-unsafe-swiftshader'])
        t=Live(b,url)
        try:
            t.issue('Box Width=2m Depth=3m Height=4m');t.committed(0,'box');t.read(1)
            with t.p.expect_download() as d:t.issue('Save File=m2-template.tomo3d.json')
            template=json.loads(Path(d.value.path()).read_text());assert template['schemaVersion']=='tomo3d.project.kernel-session/2'
        finally:t.p.close()
        failures=[]
        for name in names:
            t=Live(b,url)
            try:
                rev=fixtures[name]['kernelRevision'];t.open(fixtures[name],template)
                t.issue('SelNone');birth=t.read(rev);before={v['entityId']:v['display'] for v in birth['views']}
                start=t.mark();_,known=m['inputs'](name);t.slot(name)
                if name.startswith('Edge'):
                    n=int(name[-1]);g=[(0,-3,0),(0,3,0)] if n==2 else ([(0,-3,0),(4,0,0),(-2,-1.5,0)] if n==3 else [(0,-3,0),(0,3,0),(4,0,0),(-4,0,0)])
                    for pt in g:t.click(pt)
                    t.inspect_ghost(start,rev,1,n);t.enter()
                elif name=='Merge':
                    t.click((4,2,3));t.inspect_ghost(start,rev,1);t.enter()
                elif name=='Sphere':
                    # Snap physical pixel input onto exact integer model coordinates.
                    disable=t.p.locator('[data-osnap-dock]').get_by_role('checkbox',name='Disable',exact=True)
                    # Options must be adjusted before starting the tool, not through another command.
                    if disable.is_visible():disable.check()
                    t.click((-4,1,0));t.p.mouse.move(*t.xy((1,1,0)));t.inspect_ghost(start,rev,1)
                    cutoff=t.mark();t.p.mouse.move(*t.xy((2,1,0)));t.inspect_ghost(cutoff,rev,1);t.click((2,1,0))
                elif name=='Split':
                    t.click((-5,0,0));t.enter();expect(t.log).to_contain_text('cutting objects');t.click((0,4,0));t.inspect_ghost(start,rev,2);t.enter()
                elif name=='WireCut':
                    t.click((2,-3,-1));t.click((5,2,3));t.enter();t.issue('Z');t.issue('Depth=5m')
                    t.inspect_ghost(start,rev,2);t.enter()
                else:
                    t.click((2,0,0))
                    if name=='FilletCorners':t.enter();t.issue('Radius=1m')
                    elif name=='Divide':t.enter();t.issue('MarkEnds=No');t.issue('Segments=4')
                    t.inspect_ghost(start,rev,3 if name=='Divide' else 1);t.enter()
                ack=t.committed(start,known['type']);cmd=ack['request']['command']
                assert ack['reply']['revision']==rev+1,(name,ack)
                if name=='Sphere':
                    # CSS pointer projection is allowed subpixel error, never a radius/diameter or origin substitution.
                    assert abs(cmd['radius']-3)<.04 and math.dist(m['vec'](cmd['placement']['origin']),(-1,1,0))<.06,cmd
                if known.get('edit'):assert cmd['edit']['operation']==known['edit']['operation'],cmd
                after=t.read(rev+1);assert after['undoDepth']==birth['undoDepth']+1
                m['geometry'](name,before,{v['entityId']:v['display'] for v in after['views']})
                x=t.mark();t.canvas.focus();t.p.keyboard.press('Control+z');assert t.committed(x,'undo')['reply']['revision']==rev+2
                undo=t.read(rev+2)
                assert undo['views']==birth['views'] and undo['undoDepth']==birth['undoDepth'] and undo.get('documentGraph')==birth.get('documentGraph')
                assert not t.errors,t.errors;print('PASS physical',name,'with actual semantic readback and one Undo.',flush=True)
            except Exception as e:
                print('FAILED',name,repr(e),flush=True);t.dump();failures.append(name)
            finally:t.p.close()
        b.close();assert not failures,failures
if __name__=='__main__':main()
