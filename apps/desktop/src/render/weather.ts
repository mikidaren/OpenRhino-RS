export type CloudShape = "cumulus" | "stratus" | "cirrus";
export type WeatherSettings = Readonly<{
  enabled: boolean; shape: CloudShape; coverage: number; density: number; altitudeM: number;
  thicknessM: number; scaleM: number; softness: number; brightness: number; seed: number;
  quality: "preview" | "high"; animate: boolean; windSpeedMps: number; windBearingDeg: number;
  timeScale: number; offsetEastM: number; offsetNorthM: number;
}>;
export type SkyEnvironment = Readonly<{sky:string; visible:boolean; weather?:WeatherSettings}>;
export const defaultWeather: WeatherSettings = Object.freeze({enabled:false,shape:"cumulus",coverage:45,density:.7,
  altitudeM:1500,thicknessM:650,scaleM:1200,softness:.35,brightness:1,seed:17,quality:"preview",
  animate:false,windSpeedMps:5,windBearingDeg:90,timeScale:30,offsetEastM:0,offsetNorthM:0});
const finite=(v:unknown)=>typeof v==="number"&&Number.isFinite(v);
const ranges={coverage:[0,100],density:[0,1],altitudeM:[100,12000],thicknessM:[50,4000],scaleM:[100,12000],
  softness:[0,1],brightness:[.25,2],seed:[0,65535],windSpeedMps:[0,50],windBearingDeg:[0,360],timeScale:[1,120],
  offsetEastM:[-1e10,1e10],offsetNorthM:[-1e10,1e10]} as const;
export function validWeather(raw:unknown):WeatherSettings|undefined {
  if(!raw||typeof raw!=="object"||Array.isArray(raw))return;
  const v=raw as Record<string,unknown>;
  if(Object.keys(v).length!==Object.keys(defaultWeather).length || typeof v.enabled!=="boolean" || typeof v.animate!=="boolean" ||
     !["cumulus","stratus","cirrus"].includes(String(v.shape)) || !["preview","high"].includes(String(v.quality)))return;
  for(const [k,[min,max]] of Object.entries(ranges))if(!finite(v[k]) || Number(v[k])<min || Number(v[k])>max)return;
  if(!Number.isInteger(v.seed))return;
  return Object.freeze({...v}) as WeatherSettings;
}
export function readSkyEnvironment(raw:unknown):SkyEnvironment|undefined {
  if(!raw||typeof raw!=="object")return;
  const v=raw as Record<string,unknown>;
  if(typeof v.sky!=="string"||!/^[a-z0-9_]*$/.test(v.sky)||typeof v.visible!=="boolean")return;
  const weather=v.weather===undefined?undefined:validWeather(v.weather);
  if(v.weather!==undefined&&!weather)return;
  return {sky:v.sky,visible:v.visible,...weather?{weather}:{}};
}
export const cloudPresets = {
  clear:{shape:"cumulus",coverage:0,density:.7,altitudeM:1500,thicknessM:650,scaleM:1200,softness:.35,brightness:1},
  scattered:{shape:"cumulus",coverage:38,density:.75,altitudeM:1400,thicknessM:800,scaleM:1300,softness:.3,brightness:1},
  broken:{shape:"cumulus",coverage:65,density:.85,altitudeM:1200,thicknessM:1100,scaleM:1700,softness:.42,brightness:.9},
  overcast:{shape:"stratus",coverage:90,density:.9,altitudeM:800,thicknessM:500,scaleM:2600,softness:.75,brightness:.8},
  cirrus:{shape:"cirrus",coverage:32,density:.45,altitudeM:6500,thicknessM:300,scaleM:2800,softness:.65,brightness:1.2},
} satisfies Record<string,Partial<WeatherSettings>>;
// Bearing is the direction of travel, clockwise from model north (+Y), in degrees.
export function advanceWind(settings:WeatherSettings,seconds:number):Pick<WeatherSettings,"offsetEastM"|"offsetNorthM"> {
  const distance=settings.windSpeedMps*settings.timeScale*Math.max(0,seconds);
  const angle=settings.windBearingDeg*Math.PI/180;
  return {offsetEastM:settings.offsetEastM+Math.sin(angle)*distance,offsetNorthM:settings.offsetNorthM+Math.cos(angle)*distance};
}
// Export time is the authored video timeline, not the wall-clock render duration.
export function weatherAtFrame(env:SkyEnvironment,frame:number,fps:number):SkyEnvironment{
  const w=env.weather;if(!w?.enabled||!w.animate||!(fps>0)||!Number.isFinite(frame))return env;
  return {...env,weather:{...w,...advanceWind(w,Math.max(0,frame)/fps)}};
}
const clamp=(x:number)=>Math.max(0,Math.min(1,x));
const smooth=(x:number)=>{const t=clamp(x);return t*t*(3-2*t);};
const lerp=(a:number,b:number,t:number)=>a+(b-a)*t;
function hash(x:number,y:number,z:number,seed:number){
  let h=(Math.imul(x,73856093)^Math.imul(y,19349663)^Math.imul(z,83492791)^Math.imul(seed,1640531527))|0;
  h=Math.imul(h^(h>>>16),0x45d9f3b);h=Math.imul(h^(h>>>16),0x45d9f3b);
  return ((h^(h>>>16))>>>0)/4294967295;
}
function noise(x:number,y:number,z:number,seed:number){
  const a=Math.floor(x),b=Math.floor(y),c=Math.floor(z),u=smooth(x-a),v=smooth(y-b),w=smooth(z-c);
  const xy=(k:number)=>lerp(lerp(hash(a,b,k,seed),hash(a+1,b,k,seed),u),lerp(hash(a,b+1,k,seed),hash(a+1,b+1,k,seed),u),v);
  return lerp(xy(c),xy(c+1),w);
}
function cloudShape(x:number,y:number,z:number,s:WeatherSettings){
  // The density is a 3-D field in an atmospheric slab, not a painted decal.
  // Cirrus shape is intrinsic; changing wind bearing never rotates a frozen sky.
  if(s.shape==="cirrus"){x*=.28;y*=1.8;}
  const vertical=s.shape==="stratus"?z*.65:s.shape==="cirrus"?z*1.8:z*1.25;
  const broad=noise(x,y,vertical,s.seed),detail=noise(2.1*x+8,2.1*y-9,2.1*vertical+3,s.seed+31),grain=noise(4.7*x,4.7*y,4.7*vertical,s.seed+67);
  const field=broad*.65+detail*.26+grain*.09;
  const edge=.04+s.softness*.25,threshold=1-s.coverage/100;
  const profile=s.shape==="stratus"?smooth(z*8)*smooth((1-z)*8):Math.sin(Math.PI*z)**.65;
  return smooth((field-threshold+edge)/(2*edge))*profile;
}
export type WeatherRadiance={width:number;height:number;pixels:Float32Array};
/** Equirectangular radiance with +Z up in TOMO's renderer; top row is sky. */
export function buildWeatherRadiance(s:WeatherSettings,width=s.quality==="high"?512:256,height=width/2):WeatherRadiance {
  const pixels=new Float32Array(width*height*4),steps=s.quality==="high"?12:7;
  const active=s.coverage>0&&s.density>0;
  for(let j=0;j<height;j++){
    const elevation=(.5-(j+.5)/height)*Math.PI,z=Math.sin(elevation),horizontal=Math.cos(elevation);
    const up=clamp(z),horizon=Math.pow(up,.35),ground=clamp(-z*5);
    const clear=[lerp(.64,.15,horizon),lerp(.78,.36,horizon),lerp(.91,.76,horizon)];
    for(let i=0;i<width;i++){
      let r=lerp(clear[0],.25,ground),g=lerp(clear[1],.27,ground),b=lerp(clear[2],.28,ground);
      if(active&&z>.012){
        const phi=((i+.5)/width-.5)*2*Math.PI,dx=horizontal*Math.cos(phi),dy=horizontal*Math.sin(phi);
        let transmitted=1,light=0;
        for(let k=0;k<steps&&transmitted>.015;k++){
          const f=(k+.5)/steps,dist=(s.altitudeM+f*s.thicknessM)/z;
          const x=(dx*dist-s.offsetEastM)/s.scaleM,y=(dy*dist-s.offsetNorthM)/s.scaleM;
          const amount=cloudShape(x,y,f,s),extinction=1-Math.exp(-5*s.density*amount*Math.min(5,1/z)/steps);
          // Shade the interior by optical depth/height without inventing a
          // directional sun or geometrical cloud shadow. Solar light stays independent.
          const luminance=(.48+.48*f+.16*(1-amount))*s.brightness;
          light+=transmitted*extinction*luminance;transmitted*=1-extinction;
        }
        const fade=smooth((z-.012)/.045);
        r=lerp(r,r*transmitted+light,fade);g=lerp(g,g*transmitted+light*1.025,fade);b=lerp(b,b*transmitted+light*1.055,fade);
      }
      const p=(j*width+i)*4;pixels[p]=r;pixels[p+1]=g;pixels[p+2]=b;pixels[p+3]=1;
    }
  }
  return {width,height,pixels};
}
