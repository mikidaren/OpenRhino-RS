#!/usr/bin/env bash
# Actual four-stream comparison: baseline/native, baseline/WASM, candidate/native, candidate/WASM.
# Usage: differential.sh BASELINE CANDIDATE OUT J2_INPUT_JSON I5_CORPUS_JSON
set -euo pipefail
old=$(realpath "$1"); new=$(realpath "$2"); out=$(realpath -m "$3"); j2=$(realpath "$4"); i5=$(realpath "$5")
test ! -e "$out"; mkdir -p "$out"; printf '{}\n' >"$out/empty.json"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:?absolute coordinated target required}" CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_BUILD_JOBS=2
export CARGO_TARGET_DIR="$(realpath -m "$CARGO_TARGET_DIR")"
snapshot(){ (cd "$1"; find crates -type f \( -name '*.rs' -o -name Cargo.toml \) -print0|sort -z|xargs -0 sha256sum;sha256sum Cargo.toml Cargo.lock); }
for p in old new; do snapshot "${!p}" > "$out/$p-source-before.sha256"; done
# Reuse exact four carrier bodies in a single compile per root/target.
src="$out/common-carrier";mkdir -p "$src/j2"
python3 - "$new" "$src" <<'PYCODE'
from pathlib import Path
import re,sys
root,dst=map(Path,sys.argv[1:])
for mode,name in [('j2','j2_portable'),('j3','j3_portable'),('j4','j4_portable'),('i5','i5_step_portable')]:
    src=root/'bench'/name/'src';target=dst/'j2'/'mod.rs' if mode=='j2' else dst/(mode+'.rs')
    s=(src/'lib.rs').read_text()
    pattern=r'(?m)^#\[cfg_attr\(target_arch\s*=\s*"wasm32",\s*wasm_bindgen::prelude::wasm_bindgen\)\]\n'
    s,n=re.subn(pattern,'',s);assert n==1,(mode,n)
    target.write_text(s)
    if mode=='j2':
        for f in src.glob('*.rs'):
            if f.name not in ('lib.rs','main.rs'):(dst/'j2'/f.name).write_bytes(f.read_bytes())
(dst/'lib.rs').write_text(r'''mod j2; mod j3; mod j4; mod i5;
#[cfg_attr(target_arch="wasm32",wasm_bindgen::prelude::wasm_bindgen)]
pub fn run(raw:&str)->Vec<u8>{
 let (mode,content)=raw.split_once('\n').unwrap();
 match mode{"j2"=>j2::run(content),"j3"=>j3::run(content),"j4"=>j4::run(content),"i5"=>i5::run(content),_=>panic!("unknown mode")}
}
''')
(dst/'main.rs').write_text('use std::io::{Read,Write};fn main(){let mut s=String::new();std::io::stdin().read_to_string(&mut s).unwrap();std::io::stdout().write_all(&j5_diff_portable::run(&s)).unwrap();}\n')
t=(root/'bench/j2_portable/Cargo.toml.template').read_text().replace('j2-io-portable','j5-diff-portable',1)
assert 'tomo-blueprint' not in t
t=t.replace('[dependencies]','[dependencies]\ntomo-blueprint={path="@BASE@/crates/tomo-blueprint"}',1)
(dst/'Cargo.toml.template').write_text(t)
PYCODE
(cd "$src";find . -type f -print0|sort -z|xargs -0 sha256sum)>"$out/common-carrier.sha256"
for mode in j2 j3 j4 i5; do
  case "$mode" in j2) inp="$j2";; i5) inp="$i5";; *) inp="$out/empty.json";; esac
  { printf '%s\n' "$mode"; cat "$inp"; } > "$out/$mode-input.txt"
done
sha256sum "$out/"*-input.txt >"$out/all-inputs.sha256"
run(){ local repo=$1 side=$2 dst="$out/$2-carrier";mkdir -p "$dst/src"
 cp -R "$src/." "$dst/src/";rm "$dst/src/Cargo.toml.template"
 sed "s|@BASE@|$repo|g" "$src/Cargo.toml.template" > "$dst/Cargo.toml"
 cp "$repo/Cargo.lock" "$dst/Cargo.lock"
 local manifest="$dst/Cargo.toml"
 cargo metadata --manifest-path "$manifest" --offline --no-deps --format-version 1 >"$dst/metadata.json"
 python3 - "$repo" "$dst/metadata.json" <<'PYCODE'
import json,sys,pathlib
r=pathlib.Path(sys.argv[1])/'crates';meta=json.load(open(sys.argv[2]));p=[x for package in meta['packages'] for x in package['dependencies'] if x['name'].startswith('tomo-')];assert len(p)>=5 and all(x['path'] and pathlib.Path(x['path']).is_relative_to(r) for x in p)
PYCODE
 cargo build --manifest-path "$manifest" --offline >"$dst/native-build.log" 2>&1
 local native="$CARGO_TARGET_DIR/debug/j5-diff-portable"
 sha256sum "$native" >"$dst/native-binary.sha256"
 for mode in j2 j3 j4 i5; do mkdir -p "$out/$mode-$side";"$native" <"$out/$mode-input.txt" >"$out/$mode-$side/native.bin";done
 cargo build --manifest-path "$manifest" --offline --lib --target wasm32-unknown-unknown >"$dst/wasm-build.log" 2>&1
 local wasm="$CARGO_TARGET_DIR/wasm32-unknown-unknown/debug/j5_diff_portable.wasm";sha256sum "$wasm" >"$dst/wasm-binary.sha256"
 wasm-bindgen --target nodejs --out-dir "$dst/wasm" "$wasm" >>"$dst/wasm-build.log" 2>&1
 for mode in j2 j3 j4 i5; do node "$new/bench/i5_step_portable/run-node.cjs" "$dst/wasm/j5_diff_portable.js" "$out/$mode-input.txt" >"$out/$mode-$side/wasm.bin";cmp "$out/$mode-$side/native.bin" "$out/$mode-$side/wasm.bin";done
}
run "$old" old
run "$new" new
(cd "$src";sha256sum -c "$out/common-carrier.sha256") >"$out/common-carrier-verify.log"
sha256sum -c "$out/all-inputs.sha256" >"$out/all-inputs-verify.log"
for mode in j2 j3 j4 i5;do cmp "$out/$mode-old/native.bin" "$out/$mode-new/native.bin";cmp "$out/$mode-old/wasm.bin" "$out/$mode-new/wasm.bin";sha256sum "$out/$mode-old/"{native,wasm}.bin "$out/$mode-new/"{native,wasm}.bin;done
for z in old new;do for n in 1 2;do d="$out/nodes-$z-$n";mkdir "$d";(cd "${!z}";TOMO_I5_NODE_WITNESS="$d" TOMO_I5_PRESET_WITNESS="$d" cargo test -p tomo-blueprint collect_real_node_behavior_receipts --offline >"$d/test.log" 2>&1);done;done
for d in "$out"/nodes-*;do cmp "$out/nodes-old-1/normalized.bin" "$d/normalized.bin";done
# Preset parameter maps have HashMap key order; preserve raw inputs, compare
# parsed objects (no value, array, port, or node-id normalization).
python3 - "$out" <<'PYCODE'
import pathlib,json,sys
p=pathlib.Path(sys.argv[1]);base=p/'nodes-old-1'
def preset(path):return json.loads(path.read_text(),parse_int=lambda s:('integer-lexeme',s),parse_float=lambda s:('float-lexeme',s))
for d in p.glob('nodes-*'):
 for n in range(5):
  name=f'preset-{n}.json';assert preset(base/name)==preset(d/name),(d,name)
PYCODE
for z in old new;do snapshot "${!z}" >"$out/$z-source-after.sha256";cmp "$out/$z-source-before.sha256" "$out/$z-source-after.sha256";done
python3 - "$out" <<'PY'
import pathlib,sys,json,struct,hashlib
p=pathlib.Path(sys.argv[1]);b=(p/'nodes-old-1'/'normalized.bin').read_bytes();i=0;n=[]
while i<len(b):
 k,=struct.unpack_from('<Q',b,i);i+=8;v=b[i:i+k];assert len(v)==k;n.append(json.loads(v)['kind']);i+=k
assert i==len(b) and len(n)==len(set(n))==113
def digest(v):return hashlib.sha256(v).hexdigest()
rows={}
for tag in ('j2','j3','j4','i5'):
 raw=[(p/f'{tag}-{z}'/f'{mode}.bin').read_bytes()for z in ('old','new') for mode in ('native','wasm')]
 assert len(raw[0])>0 and all(r==raw[0] for r in raw)
 rows[tag]={'bytes':len(raw[0]),'sha256':digest(raw[0]),'streams':4}
res={'passed':True,'carriers':rows,'node_native_normalized':{'branches':len(n),'bytes':len(b),'sha256':digest(b),'streams':4,'normalization':'only generated display UUIDv4; no geometry normalization'},'preset_definitions':5,'preset_comparison':'unordered JSON object keys only; exact numeric lexemes'}
(p/'parity.json').write_text(json.dumps(res,indent=2)+'\n');print(json.dumps(res))
PY
