# Parametric guardrail example

Open the Blueprint editor (F4), then click **Guardrail Example** (栏杆示例) on the
toolbar of a new, untitled blueprint. The sample does not overwrite existing
graphs or bake geometry into the scene. The entry is shown only when the
current evaluator's node catalog contains the required nodes and matching ports.

The stock graph divides an arc by travel distance, places cylindrical posts at
the division points, and sweeps and raises a top rail along the same path.
Change **Guard height**, **Post count**, **Post radius**, **Rail radius**,
**Arc radius** or **Base elevation** to regenerate the layout. Save the project
to preserve the graph, its parameters and wires. Bake only when a separate copy
of the result is needed as ordinary CAD geometry.

To experiment with a straight or custom path, wire a supported Curve output
to both **Divide path** and **Sweep rail**. Recompile and inspect junctions and
ends. The example supplies editable concept geometry, not certified height or
spacing requirements, fabrication details, loads, end treatment or anchorage.
