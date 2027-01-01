export type PhysicsSolveMetrics=Readonly<{
  iterations:number; particleCount:number; maxFreeForce:number; maxDistanceError:number;
  maxAngleError:number; maxPenetration:number;
}>;
export type PhysicsSolveReport=Readonly<{node:string}&(
  {status:"equilibrium"|"iteration_limit"|"stalled";metrics:PhysicsSolveMetrics}|
  {status:"invalid"|"unavailable";metrics?:never}
)>;

