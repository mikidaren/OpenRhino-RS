#!/usr/bin/env python3
"""Exercise actual subprocess interruption after durable start, before result."""
import argparse,hashlib,json,pathlib,subprocess,time,uuid,os
p=argparse.ArgumentParser();p.add_argument("--cli",type=pathlib.Path,required=True);p.add_argument("--out",type=pathlib.Path,required=True);a=p.parse_args()
cli=a.cli.resolve();assert cli.is_file() and not a.out.exists()
a.out.mkdir()
def sha(x):return hashlib.sha256(x).hexdigest()
def call(args):
 r=subprocess.run([str(cli),*map(str,args)],capture_output=True,check=True);return json.loads(r.stdout)
def put(path,v):path.write_text(json.dumps(v));return path
def placement(x):return {'origin':{'x':float(x),'y':0.,'z':0.},'x_axis':{'x':1.,'y':0.,'z':0.},'y_axis':{'x':0.,'y':1.,'z':0.},'normal':{'x':0.,'y':0.,'z':1.}}
seed=put(a.out/'seed.json',{'schema':'tomo.cli.kernel-batch/1','expected_revision':0,'commands':[{'type':'box','id':f'C{i}','placement':placement(i*8),'width':.5,'depth':.5,'height':3.6}for i in range(200)]})
cp=a.out/'original.checkpoint.json'
call(['kernel','apply','--commands',seed,'--checkpoint-out',cp])
original=cp.read_bytes();assert len(original)<8*1024*1024
def init(name):
 store=a.out/name
 r=call(['kernel','request-store','init',store,cp])
 assert r['revision']==200
 req=put(a.out/(name+'-request.json'),{'schema':'tomo.cli.durable-request/1','document_id':r['document_id'],'incarnation':r['incarnation'],'expected_revision':200,'request_id':str(uuid.uuid4()),'command':{'type':'move','body':'C0','world_displacement':{'x':0.,'y':2.,'z':0.}}})
 return store,req
store,req=init('crash-before-terminal')
child=subprocess.Popen([str(cli),'kernel','request-store','apply',str(store),str(req)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
deadline=time.monotonic()+30
while not (store/'started.json').is_file() and child.poll() is None and time.monotonic()<deadline:
 time.sleep(.001)
assert (store/'started.json').is_file() and not (store/'terminal.json').exists() and child.poll() is None
child.kill();code=child.wait(timeout=10);assert code<0 and not (store/'terminal.json').exists()
marker=(store/'started.json').read_bytes()
status=call(['kernel','request-store','status',store,req]);retry=call(['kernel','request-store','apply',store,req])
assert status['status']==retry['status']=='unknown' and not (store/'terminal.json').exists() and (store/'started.json').read_bytes()==marker
store2,req2=init('lost-stdout')
# Actual subprocess finishes; intentionally discard its response. This is
# lost response simulation, not a claim of killing after result publication.
r=subprocess.run([str(cli),'kernel','request-store','apply',str(store2),str(req2)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
assert r.returncode==0 and (store2/'terminal.json').is_file()
terminal=(store2/'terminal.json').read_bytes();s=call(['kernel','request-store','status',store2,req2]);r=call(['kernel','request-store','apply',store2,req2])
assert s==r and s['status']=='committed' and s['reply']['revision']==201 and (store2/'terminal.json').read_bytes()==terminal
assert cp.read_bytes()==original
print(json.dumps({'native_cli_sha256':sha(cli.read_bytes()),'original_checkpoint_sha256':sha(original),'body_count':200,'crash_after_marker_before_terminal':{'actual_process_exit':code,'status':status['status'],'retry':retry['status'],'no_terminal':True},'discarded_stdout_after_terminal':{'status':s['status'],'revision':s['reply']['revision'],'retry_terminal_bytes_identical':True},'power_loss_certified':False,'scope':'trusted isolated one-slot native store, no live desktop'},indent=2))
