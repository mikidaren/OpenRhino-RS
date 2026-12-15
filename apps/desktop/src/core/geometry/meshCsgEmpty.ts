// No surviving polygons is different from a present but invalid shell.
// Preserve the old error text for existing mesh/Blueprint consumers.
export class MeshCsgEmptyResult extends Error {
  constructor() {
    super("meshCsg: resulting mesh is empty");
  }
}
