type Action="dragging"|"selecting"|"orbiting"|"picking";
type Route="gumball"|"canvas";

// Only the pointer that claimed the interaction may update or terminate it.
// Camera math and pinch tracking remain inside OrbitControls. Neither a
// foreign pointer nor the second window listener consumes the release.
export class PointerOwner {
  private active?:{mode:Action;id:number};
  get mode(){return this.active?.mode ?? "idle";}
  begin(mode:Action,id:number){
    if (typeof mode !== "string" || !Number.isFinite(id)) return false;
    if (this.active) return false;
    this.active={mode,id};
    return true;
  }
  owns(route:Route,id:number){
    return this.active?.id===id && (route==="gumball")===(this.mode==="dragging");
  }
  end(route:Route,id:number){
    return this.owns(route,id) && this.cancel(route);
  }
  cancel(route:Route){
    if(!this.active || !this.owns(route,this.active.id))return false;
    this.active=undefined;
    return true;
  }
}
