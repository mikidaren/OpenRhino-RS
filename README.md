# OpenRhino-RS

**Open-source Rhino + Unreal-Engine-Blueprint-style Parametric Grasshopper, written in Rust + Tauri (Windows), with live FreeCAD STEP/IGES & Macro integration.**

> 用 Rust 重写的开源 Rhino 与「类 UE 蓝图」极简参数化 Grasshopper（Windows 优先），支持与开源 CAD（FreeCAD）通过 STEP/IGES 与实时宏双向联动。

## Highlights

- **Pure-Rust Parametric & CAD Kernel (`openrhino-geom`)**: Right-handed Z-up CAD math, Curves (Line, Circle, Arc, Rectangle, Polygon, Helix, Cubic B-Spline/NURBS), Solids (Box, Cylinder, Sphere, Extrude, Revolve, Loft, Pipe, Linear/Polar Array, Twist), clean Rhino wireframe edge extraction, and pure-Rust **STEP AP214 / IGES / OBJ / STL** export & import.
- **UE-Blueprint-Style Grasshopper (`openrhino-blueprint`)**:
  - Replaces opaque Grasshopper DataTree graft/flatten rules with **Unreal Engine Blueprint** ergonomics: white **Exec** flow pins (`OnBuild` → geometry build chain → `ViewportOutput` / `ExportSTEP` / `SendToFreeCAD`) + color-coded typed data pins (Float, Int, Bool, Vec3, Plane, Curve, Geometry, List) + Pure Function evaluation.
  - Built-in parametric presets: **Twisted Parametric Tower**, **Ribbed Pavilion**, and **Parametric Flange (FreeCAD Ready)**.
- **Live FreeCAD Bridge (`openrhino-freecad`)**:
  - Auto-detects Windows FreeCAD installations (`FreeCADCmd.exe` / `FreeCAD.exe`).
  - One-click **Send to FreeCAD** & installable `OpenRhinoLiveSync.FCMacro` for live viewport reload inside FreeCAD.
  - Headless FreeCAD B-Rep boolean ops (`Union`, `Difference`, `Intersection`) & high-precision STEP/IGES tessellation with pure-Rust standalone fallback.
- **Windows Desktop App (`apps/desktop`)**:
  - **Tauri v2** native Windows shell + **Three.js** Rhino-style 3D viewport (Shaded / Wireframe / Ghosted / X-Ray, CPlane grid, Perspective/Top/Front/Right views, Rhino Command Bar).
  - Custom **UE5 Blueprint Node Canvas** (dark Blueprint grid, Bezier wires, right-click searchable node palette, inline sliders, live Compile/Build button & per-node profiling).

## Workspace Layout

```text
OpenRhino-RS/
├── crates/
│   ├── openrhino-geom/       # Rust CAD geometry, NURBS/curves, solids, STEP/IGES/OBJ/STL I/O
│   ├── openrhino-blueprint/  # UE-Blueprint-style parametric graph engine & presets
│   └── openrhino-freecad/    # FreeCAD Windows detector, headless B-Rep bridge & live macro
├── freecad/
│   └── OpenRhinoLiveSync.FCMacro
└── apps/
    └── desktop/              # Tauri v2 + React + TypeScript + Three.js + UE Blueprint Canvas
```

## Quickstart (Windows)

```powershell
# 1. Run Rust unit tests
cargo test --workspace --exclude openrhino-desktop

# 2. Install desktop UI dependencies
cd apps/desktop
npm install

# 3. Run in browser preview mode (fast iteration)
npm run dev

# 4. Run full Windows Tauri desktop app (Rust backend + WebView2)
npm run tauri dev
```

## License

MIT — see [LICENSE](LICENSE).
