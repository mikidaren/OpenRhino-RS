/** Report a captured creation that is genuinely still awaiting its exact
 * owner / native result. Normal fast commands produce no extra log line. */
export const CREATING_EXACT_GEOMETRY="Creating exact geometry; please wait.";
export function slowExactCreationNotice(current:()=>boolean,report:()=>void,delay=180){
  const timer=setTimeout(()=>{if(current())report();},delay);
  return ()=>clearTimeout(timer);
}
