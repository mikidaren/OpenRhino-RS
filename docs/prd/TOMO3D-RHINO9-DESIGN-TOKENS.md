# TOMO3D Rhino 9 Design Tokens & Chrome Scale Spec

> Single source of truth for typography, icon sizing, and dark-slate surface hierarchy under Rhino 9 mode (`--tomo-ui-scale`, default `1.35`). Every token is zoom-normalized (`calc(px / 1.35)`) so rendered visual size matches real pixels at `135%` and scales proportionally at `100% / 120% / 150%`.

## 1. Typography Scale (5 Disciplined Tiers)

| Token | Visual Size (`135%`) | Weight | Usage |
| :--- | :---: | :---: | :--- |
| `--ui-fs-title` | `13px` | `600` | Menu bar, Command input, Right Dock panel title (`图层` / `属性` / `说明`) |
| `--ui-fs-tab` | `12.5px` | `550` | 15 top ribbon tabs (text-only for zero clipping) |
| `--ui-fs-body` | `12px` | `500` | Ribbon action buttons, Layer search/rows, Inspector fields, Status bar, Popovers |
| `--ui-fs-meta` | `11px` | `500` | Command history, Layer column header/badges/footer |
| `--ui-fs-micro` | `10px` | `500` | Right rail 2-char micro-labels |

## 2. Icon & Slot Scale

| Region | Slot | Icon Size | Optical Fill | Notes |
| :--- | :---: | :---: | :---: | :--- |
| Top Ribbon (15 tabs) | `32×32px` | `22×22px` | ~69% | Pure icon-only (hover tooltip shows full name); zero truncated labels |
| Left 2-Col Palette & Flyouts | `34×34px` | `24×24px` | ~71% | Bold solid Rhino 9 shading; crisp SVG corner triangle |
| Layer Sub-Toolbar (+15%) | `32×32px` | `18×18px` | ~56% | Single row, non-emoji SVG row icons |
| Right Vertical Rail (`48px`) | `44×40px` | `24×24px` | ~55% | All 7 real panels enabled by default + prominent `+` (34-panel picker) |

## 3. Dark Slate Surface Palette

- Frame / Rail base: `#1b1c20`
- Left Palette / Layer Dock: `#25262a`
- Panel / Dock header: `#2c2e33`
- Flyout / Popover elevated card: `#26282d` (`1px solid #484d59`)
- Control / Hover tile: `#343841` (hover `#3e4450`)
- Active highlight: `#244775` / `#313640` with `#2d74da` / `#5fa6ff` accent
