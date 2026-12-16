import {useId} from "react";
import type { ENVIRONMENTS } from "./settings";

export type Panorama = typeof ENVIRONMENTS[number];

/** Original small vector illustrations. They are UI thumbnails, not HDR images. */
export function LandscapeThumbnail({panorama}:{panorama:Panorama}){
  const gradient=useId();
  const [sky,horizon,far,near,sun]=panorama.colors;
  const alternate=panorama.motif%3;
  const peaks=[
    "M0 57 17 45 32 47 50 37 64 47 76 42 97 50 109 36 120 40 141 50 160 41V88H0Z",
    "M0 49 13 46 30 46 42 40 58 48 73 47 90 54 107 45 122 48 139 43 160 51V88H0Z",
    "M0 59 18 47 33 53 48 42 59 54 74 37 92 50 109 46 124 53 145 43 160 51V88H0Z",
  ][alternate];
  const ground=[
    "M0 69Q40 56 79 67T160 63V90H0Z",
    "M0 76Q40 62 61 72T122 65 160 69V90H0Z",
    "M0 71Q27 52 57 64T109 68 160 60V90H0Z",
  ][alternate];
  return <svg aria-hidden="true" focusable="false" viewBox="0 0 160 90" preserveAspectRatio="xMidYMid slice">
    <defs><linearGradient id={gradient} x1="0" x2="0" y1="0" y2="1">
      <stop stopColor={sky}/><stop offset="100%" stopColor={horizon}/>
    </linearGradient></defs>
    <rect width="160" height="90" fill={`url(#${gradient})`}/>
    {panorama.collection==="studio" ? <>
      <path d="M0 0h32v71H0zM128 0h32v71h-32z" fill={far}/>
      <path d="M0 73 34 48h92l34 25v17H0z" fill={near}/>
      <path d="M38 12h30v23H38zM91 15h24v20H91z" fill={sun} opacity=".72"/>
      <path d="M18 72H143" stroke={horizon} opacity=".5"/>
    </> : <>
      <circle cx={107-alternate*29} cy={21+alternate*4} r={8-alternate} fill={sun}
        opacity={panorama.id==="soft-overcast" ? ".36" : ".88"}/>
      <path d="M0 27h32m10-7h27m33 6h40m-25 10h29" stroke="#fff" strokeWidth="3" strokeLinecap="round" opacity=".35"/>
      <path d={peaks} fill={far}/>
      <path d={ground} fill={near}/>
      {panorama.id==="forest-edge" ? [14,28,44,119,136,148].map((x,i)=>
        <path key={x} d={`M${x} ${54+i%3*6}l-6 18h12Z`} fill="#24443d" opacity=".85"/>)
        : <path d="M15 77h42m12-3h35m-49 9h46m12-9h30" stroke={horizon} strokeLinecap="round" opacity=".48"/>}
    </>}
  </svg>;
}
