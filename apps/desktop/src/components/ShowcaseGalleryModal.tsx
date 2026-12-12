import { useEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { FlaskConical, Landmark, Search, Shapes, X } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { AppLanguage } from "../i18n/index";
import type { ShowcaseId } from "../core/blueprint/showcase";

/*
 * Wave P-4E — TOMO3D bilingual showcase gallery (LAZY-LOADED).
 *
 * One standalone modal cataloguing all built-in showcases in four crisp
 * categories, with live ZH/EN search, offline-only geometric gradient badges
 * plus local static 16:10 renders for every showcase (no remote
 * requests) and one-click loading. Every React hook lives
 * ABOVE the `if (!open) return null` early return.
 */

export type ShowcaseGalleryCategory = "all" | "architecture" | "parametric" | "research";
type ItemCategory = Exclude<ShowcaseGalleryCategory, "all">;

export interface ShowcaseGalleryItem {
  id: ShowcaseId;
  category: ItemCategory;
  titleZh: string;
  titleEn: string;
  descZh: string;
  descEn: string;
  tags: string[];
  /** Refined featured treatment for the two flagship showcases only. */
  featured?: boolean;
  /** Local static 16:10 render URL (BASE_URL-relative, never remote). */
  image?: string;
}

export interface ShowcaseGalleryModalProps {
  open: boolean;
  onClose: () => void;
  onLoadShowcase: (id: ShowcaseId) => void;
  language?: AppLanguage;
}

/* ------------------------------------------------------------------ */
/* Curated catalog — all built-in showcases                           */
/* ------------------------------------------------------------------ */

export const SHOWCASE_GALLERY_ITEMS: ShowcaseGalleryItem[] = [
  // ---- 建筑 / Architecture — featured flagships first ----
  {
    id: "tidal_hall",
    category: "architecture",
    featured: true,
    image: `${import.meta.env.BASE_URL}gallery/tidal_hall.webp`,
    titleZh: "潮汐大厅",
    titleEn: "Tidal Hall",
    descZh: "临水玻璃音乐厅覆以起伏的木肋，屋脊如潮汐般涨落，与堤岸景观相衔接。",
    descEn: "A waterfront glass concert pavilion wrapped in undulating timber ribs whose roofline rises and falls like the tide.",
    tags: ["Timber Ribs", "Glass", "Waterfront"],
  },
  {
    id: "sky_terraces",
    category: "architecture",
    featured: true,
    image: `${import.meta.env.BASE_URL}gallery/sky_terraces.webp`,
    titleZh: "云阶双塔",
    titleEn: "Sky Terraces",
    descZh: "两座阶梯退台塔楼以空中连廊相连，层层种植露台向城市展开。",
    descEn: "Two planted stepped towers linked by a skybridge, their green terraces stepping back toward the city.",
    tags: ["Skybridge", "Terraced", "Planted"],
  },
  {
    id: "kinetic",
    category: "architecture",
    image: `${import.meta.env.BASE_URL}gallery/kinetic.webp`,
    titleZh: "动态遮阳立面",
    titleEn: "Kinetic Shading Facade",
    descZh: "由可动百叶构成的响应式立面，随日照角度实时调节遮阳与采光。",
    descEn: "A responsive facade of actuated louvers that tune shade and daylight to the sun angle in real time.",
    tags: ["Kinetic", "Viridis", "Louvers"],
  },
  {
    id: "unite",
    category: "architecture",
    image: `${import.meta.env.BASE_URL}gallery/unite.webp`,
    titleZh: "UNITE 参数化塔楼",
    titleEn: "UNITE Parametric Tower",
    descZh: "以模块化面板与渐变轮廓生成的高层塔楼，展示参数化表皮细分。",
    descEn: "A high-rise tower of modular panels and a graded silhouette, demonstrating parametric skin subdivision.",
    tags: ["Parametric", "SubD", "Panel"],
  },
  {
    id: "som",
    category: "architecture",
    image: `${import.meta.env.BASE_URL}gallery/som.webp`,
    titleZh: "SOM 摩天楼",
    titleEn: "SOM Skyscraper",
    descZh: "玻璃幕墙超高层原型，以彩色映射呈现结构与日照性能。",
    descEn: "A glass-curtain-wall supertall prototype with color-mapped structural and solar performance.",
    tags: ["Tower", "Glass", "Turbo"],
  },
  {
    id: "harbin",
    category: "architecture",
    image: `${import.meta.env.BASE_URL}gallery/harbin.webp`,
    titleZh: "哈尔滨歌剧院",
    titleEn: "Harbin Opera House",
    descZh: "自由曲面壳体标志性建筑，展示复杂双曲面表皮的离散化构建。",
    descEn: "A landmark free-form shell demonstrating the discretisation of complex double-curved skins.",
    tags: ["Freeform", "SubD", "Landmark"],
  },

  // ---- 参数化结构 / Parametric ----
  {
    id: "catenary_pavilion",
    category: "parametric",
    image: `${import.meta.env.BASE_URL}gallery/catenary_pavilion.webp`,
    titleZh: "悬链线展亭",
    titleEn: "Catenary Pavilion",
    descZh: "由悬链线网格生成的薄壳展亭，以纯轴受压承载体现高效结构形态。",
    descEn: "A thin-shell pavilion grown from a catenary net, carrying load in near-pure axial compression.",
    tags: ["Catenary", "FEM", "Shell"],
  },
  {
    id: "multipipe_canopy",
    category: "parametric",
    image: `${import.meta.env.BASE_URL}gallery/multipipe_canopy.webp`,
    titleZh: "多管编织顶棚",
    titleEn: "Multi-Pipe Canopy",
    descZh: "多组长曲线管状构件交织成的轻质顶棚，展示管状构件的参数化排布。",
    descEn: "A lightweight canopy woven from families of curved tubular members, showcasing parametric tube arrays.",
    tags: ["Tube", "Weave", "Parametric"],
  },
  {
    id: "voronoi_pavilion",
    category: "parametric",
    image: `${import.meta.env.BASE_URL}gallery/voronoi_pavilion.webp`,
    titleZh: "Voronoi 展亭",
    titleEn: "Voronoi Pavilion",
    descZh: "由 Voronoi 细胞单元构成的轻质围护，以渐变密度组织空间与结构。",
    descEn: "A lightweight envelope of Voronoi cells organised by graded density into space and structure.",
    tags: ["Voronoi", "Cellular", "Turbo"],
  },
  {
    id: "diagrid_tower",
    category: "parametric",
    image: `${import.meta.env.BASE_URL}gallery/diagrid_tower.webp`,
    titleZh: "网格斜撑塔楼",
    titleEn: "Diagrid Tower",
    descZh: "菱形斜撑网格外壳的高层结构，演示外骨骼体系的受力与分格。",
    descEn: "A high-rise with a diamond diagrid exoskeleton, demonstrating load flow and panelisation.",
    tags: ["Diagrid", "Structure", "FEM"],
  },
  {
    id: "tensile_pavilion",
    category: "parametric",
    image: `${import.meta.env.BASE_URL}gallery/tensile_pavilion.webp`,
    titleZh: "张拉膜展亭",
    titleEn: "Tensile Pavilion",
    descZh: "通过找形获得的张拉膜结构，展示预应力索膜体系的曲面平衡。",
    descEn: "A form-found tensile membrane pavilion illustrating the curved equilibrium of prestressed cable-net systems.",
    tags: ["Tensile", "Membrane", "Form-Finding"],
  },

  // ---- 前沿科研 / Research Lab ----
  {
    id: "commercial_cluster",
    category: "research",
    image: `${import.meta.env.BASE_URL}gallery/commercial_cluster.webp`,
    titleZh: "商业建筑群",
    titleEn: "Commercial Cluster",
    descZh: "多体量城市商业综合体，按容积率与高度生成可分析的体块集群。",
    descEn: "A multi-mass urban commercial complex generated as an analysable cluster by FAR and height.",
    tags: ["Urban", "Massing", "Viridis"],
  },
  {
    id: "commercial_floorplan",
    category: "research",
    image: `${import.meta.env.BASE_URL}gallery/commercial_floorplan.webp`,
    titleZh: "商业平面图",
    titleEn: "Commercial Floorplan",
    descZh: "按功能分区组织的商业楼层平面，展示业态布局与动线划分。",
    descEn: "A commercial floorplate organised by program zones, illustrating tenant layout and circulation.",
    tags: ["Floorplan", "Program", "2D"],
  },
  {
    id: "solar_courtyard",
    category: "research",
    image: `${import.meta.env.BASE_URL}gallery/solar_courtyard.webp`,
    titleZh: "日照庭院",
    titleEn: "Solar Courtyard",
    descZh: "以庭院几何优化日照与遮阳的被动式设计研究原型。",
    descEn: "A passive-design study optimising daylight and shade through courtyard geometry.",
    tags: ["Solar", "Daylight", "Analysis"],
  },
  {
    id: "tower_core_plan",
    category: "research",
    image: `${import.meta.env.BASE_URL}gallery/tower_core_plan.webp`,
    titleZh: "塔楼核心筒平面",
    titleEn: "Tower Core Plan",
    descZh: "塔楼核心筒与标准层平面的竖向交通组织研究。",
    descEn: "A study of core and typical-floor planning for vertical circulation in towers.",
    tags: ["Core", "Plan", "Vertical"],
  },
  {
    id: "funicular_vault",
    category: "research",
    image: `${import.meta.env.BASE_URL}gallery/funicular_vault.webp`,
    titleZh: "悬索拱顶",
    titleEn: "Funicular Vault",
    descZh: "由悬链线反转得到的无弯矩拱顶，展示纯压力推力线形态。",
    descEn: "A moment-free vault derived from an inverted catenary, revealing a pure compression thrust line.",
    tags: ["Funicular", "Vault", "Thrust"],
  },
  {
    id: "concert_hall_acoustics",
    category: "research",
    image: `${import.meta.env.BASE_URL}gallery/concert_hall_acoustics.webp`,
    titleZh: "音乐厅声学",
    titleEn: "Concert Hall Acoustics",
    descZh: "音乐厅厅堂形体与声学反射分析原型，关联声线扩散与混响评估。",
    descEn: "A concert-hall geometry and reflection study linking ray diffusion to reverberation assessment.",
    tags: ["Acoustics", "Ray-Tracing", "ODEON"],
  },
  {
    id: "fifteen_min_district",
    category: "research",
    image: `${import.meta.env.BASE_URL}gallery/fifteen_min_district.webp`,
    titleZh: "15 分钟生活圈",
    titleEn: "15-Minute District",
    descZh: "以步行可达性评估街区服务覆盖的城市研究模型。",
    descEn: "An urban model assessing district service coverage through walkable accessibility.",
    tags: ["Urban", "Walkability", "Space Syntax"],
  },
  {
    id: "kinetic_facade_tower",
    category: "research",
    image: `${import.meta.env.BASE_URL}gallery/kinetic_facade_tower.webp`,
    titleZh: "动态立面塔楼",
    titleEn: "Kinetic Facade Tower",
    descZh: "集成动态遮阳单元的高层立面研究，评估自适应表皮的能耗表现。",
    descEn: "A tower study integrating kinetic shading units to evaluate the energy behaviour of adaptive skins.",
    tags: ["Kinetic", "Facade", "Turbo"],
  },
  {
    id: "transit_concourse_crowd",
    category: "research",
    image: `${import.meta.env.BASE_URL}gallery/transit_concourse_crowd.webp`,
    titleZh: "交通枢纽大厅人流",
    titleEn: "Transit Concourse Crowd",
    descZh: "枢纽大厅的疏散与人流组织仿真，对照 NFPA 130 疏散指标评估。",
    descEn: "An egress and circulation simulation of a transit concourse evaluated against NFPA 130 metrics.",
    tags: ["Crowd", "NFPA 130", "Egress"],
  },
];

/* ------------------------------------------------------------------ */
/* Category presentation metadata                                     */
/* ------------------------------------------------------------------ */

interface CategoryMeta {
  zh: string;
  en: string;
  color: string;
  gradient: string;
}

const CATEGORY_META: Record<ShowcaseGalleryCategory, CategoryMeta> = {
  all: { zh: "全部", en: "All", color: "#8aa0b6", gradient: "linear-gradient(135deg,#5b7085,#2b3440)" },
  architecture: { zh: "建筑", en: "Architecture", color: "#4fc3f7", gradient: "linear-gradient(135deg,#1e6f92,#123047)" },
  parametric: { zh: "参数化结构", en: "Parametric", color: "#b388ff", gradient: "linear-gradient(135deg,#6a4bb5,#2a1c47)" },
  research: { zh: "前沿科研", en: "Research Lab", color: "#ffb74d", gradient: "linear-gradient(135deg,#b5761b,#4a2f0c)" },
};

const CATEGORY_ICON: Record<ShowcaseGalleryCategory, LucideIcon> = {
  all: Shapes,
  architecture: Landmark,
  parametric: Shapes,
  research: FlaskConical,
};

const overlayStyle: CSSProperties = {
  position: "fixed",
  inset: 0,
  background: "rgba(8,10,14,0.68)",
  zIndex: 130,
  display: "flex",
  alignItems: "center",
  justifyContent: "center",
};

const panelStyle: CSSProperties = {
  width: "min(1040px, 95vw)",
  maxHeight: "90vh",
  overflowY: "auto",
  background: "#161a20",
  color: "#e6ebf2",
  border: "1px solid #2c333e",
  borderRadius: 12,
  boxShadow: "0 20px 70px rgba(0,0,0,0.6)",
  fontFamily: "Segoe UI, system-ui, sans-serif",
  boxSizing: "border-box",
  overflowX: "hidden",
};

const chipStyle: CSSProperties = {
  display: "inline-flex",
  alignItems: "center",
  padding: "1px 8px",
  borderRadius: 999,
  border: "1px solid #39424f",
  background: "#20262f",
  fontSize: 11,
  color: "#aeb9c8",
  maxWidth: "100%",
  boxSizing: "border-box",
  overflowWrap: "anywhere",
  wordBreak: "break-word",
};

/* ------------------------------------------------------------------ */
/* Component                                                          */
/* ------------------------------------------------------------------ */

export function ShowcaseGalleryModal({
  open,
  onClose,
  onLoadShowcase,
  language = "en",
}: ShowcaseGalleryModalProps) {
  // ---- ALL hooks above the early return ----
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<ShowcaseGalleryCategory>("all");
  const [failedImageIds, setFailedImageIds] = useState<ReadonlySet<ShowcaseId>>(() => new Set<ShowcaseId>());
  const searchRef = useRef<HTMLInputElement | null>(null);

  const categoryCounts = useMemo<Record<ShowcaseGalleryCategory, number>>(
    () => ({
      all: SHOWCASE_GALLERY_ITEMS.length,
      architecture: SHOWCASE_GALLERY_ITEMS.filter((item) => item.category === "architecture").length,
      parametric: SHOWCASE_GALLERY_ITEMS.filter((item) => item.category === "parametric").length,
      research: SHOWCASE_GALLERY_ITEMS.filter((item) => item.category === "research").length,
    }),
    [],
  );

  useEffect(() => {
    if (!open) return undefined;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  const isZh = language === "zh-CN";

  const filteredItems = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return SHOWCASE_GALLERY_ITEMS.filter((item) => {
      if (category !== "all" && item.category !== category) return false;
      if (!needle) return true;
      return (
        item.id.toLowerCase().includes(needle) ||
        item.titleZh.toLowerCase().includes(needle) ||
        item.titleEn.toLowerCase().includes(needle) ||
        item.descZh.toLowerCase().includes(needle) ||
        item.descEn.toLowerCase().includes(needle) ||
        item.tags.some((tag) => tag.toLowerCase().includes(needle))
      );
    });
  }, [query, category]);

  const categoryKeys: ShowcaseGalleryCategory[] = ["all", "architecture", "parametric", "research"];

  // ---- Early return AFTER every hook ----
  if (!open) return null;

  return (
    <div style={overlayStyle} role="presentation" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div style={panelStyle} role="dialog" aria-modal="true" aria-label={isZh ? "案例画廊" : "Showcase Gallery"}>
        {/* Header */}
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 12,
            padding: "18px 22px 14px",
            borderBottom: "1px solid #2a313b",
            background: "linear-gradient(120deg,#1b2028,#171b21)",
          }}
        >
          <div style={{ minWidth: 0, flex: "1 1 auto" }}>
            <h2 style={{ margin: 0, fontSize: 18, fontWeight: 650, letterSpacing: 0.2, overflowWrap: "anywhere" }}>
              {isZh ? "案例画廊" : "Showcase Gallery"}
            </h2>
            <p style={{ margin: "4px 0 0", fontSize: 12, color: "#93a0b1", overflowWrap: "anywhere" }}>
              {isZh
                ? `浏览全部 ${SHOWCASE_GALLERY_ITEMS.length} 个内置建筑与科研案例，一键加载到蓝图。`
                : `Browse all ${SHOWCASE_GALLERY_ITEMS.length} built-in architecture and research showcases — load any with one click.`}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            title={isZh ? "关闭 (Esc)" : "Close (Esc)"}
            aria-label={isZh ? "关闭" : "Close"}
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              width: 32,
              height: 32,
              borderRadius: 8,
              border: "1px solid #39424f",
              background: "#20262f",
              color: "#c6d0dc",
              cursor: "pointer",
            }}
          >
            <X size={16} />
          </button>
        </div>

        {/* Controls: search + category tabs */}
        <div style={{ padding: "14px 22px", display: "flex", flexDirection: "column", gap: 12 }}>
          <div style={{ position: "relative" }}>
            <Search
              size={15}
              style={{ position: "absolute", left: 10, top: "50%", transform: "translateY(-50%)", color: "#7d8b9c" }}
            />
            <input
              ref={searchRef}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={isZh ? "搜索标题、描述或标签…" : "Search titles, descriptions or tags…"}
              aria-label={isZh ? "搜索案例" : "Search showcases"}
              style={{
                width: "100%",
                boxSizing: "border-box",
                padding: "8px 12px 8px 32px",
                borderRadius: 8,
                border: "1px solid #39424f",
                background: "#1e242c",
                color: "#e6ebf2",
                fontSize: 13,
                outline: "none",
              }}
            />
          </div>

          <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
            {categoryKeys.map((key) => {
              const meta = CATEGORY_META[key];
              const active = category === key;
              return (
                <button
                  type="button"
                  key={key}
                  onClick={() => setCategory(key)}
                  style={{
                    display: "inline-flex",
                    alignItems: "center",
                    gap: 6,
                    padding: "5px 12px",
                    borderRadius: 999,
                    border: `1px solid ${active ? meta.color : "#39424f"}`,
                    background: active ? `${meta.color}22` : "#20262f",
                    color: active ? meta.color : "#aeb9c8",
                    fontSize: 12,
                    cursor: "pointer",
                    maxWidth: "100%",
                    minWidth: 0,
                    boxSizing: "border-box",
                  }}
                >
                  <span style={{ minWidth: 0, overflowWrap: "anywhere" }}>{isZh ? meta.zh : meta.en}</span>
                  <span style={{ opacity: 0.7 }}>{` (${categoryCounts[key]})`}</span>
                </button>
              );
            })}
          </div>
        </div>

        {/* Grid */}
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fill,minmax(min(290px,100%),1fr))",
            gap: 12,
            padding: "0 22px 22px",
          }}
        >
          {filteredItems.map((item) => {
            const meta = CATEGORY_META[item.category];
            const Icon = CATEGORY_ICON[item.category];
            const isFeatured = Boolean(item.featured);
            const imageSrc = item.image ?? `${import.meta.env.BASE_URL}gallery/${item.id}.webp`;
            const showThumbnail = Boolean(imageSrc) && !failedImageIds.has(item.id);
            return (
              <article
                key={item.id}
                data-featured={isFeatured ? "true" : undefined}
                style={{
                  position: "relative",
                  display: "flex",
                  flexDirection: "column",
                  gap: 8,
                  padding: 14,
                  borderRadius: 10,
                  border: isFeatured ? `1px solid ${meta.color}90` : "1px solid #303844",
                  borderLeft: `3px solid ${meta.color}`,
                  background: isFeatured
                    ? "linear-gradient(160deg,#212a35,#191e25)"
                    : "linear-gradient(160deg,#1d232b,#191e25)",
                  overflow: "hidden",
                  minWidth: 0,
                  maxWidth: "100%",
                  boxSizing: "border-box",
                  overflowWrap: "anywhere",
                }}
              >
                {showThumbnail && imageSrc ? (
                  <div
                    data-gallery-thumbnail={item.id}
                    style={{
                      position: "relative",
                      aspectRatio: "16 / 10",
                      width: "100%",
                      maxWidth: "100%",
                      boxSizing: "border-box",
                      borderRadius: 8,
                      overflow: "hidden",
                      background: meta.gradient,
                      border: `1px solid ${meta.color}55`,
                    }}
                  >
                    <img
                      src={imageSrc}
                      alt={isZh ? item.titleZh : item.titleEn}
                      width={1600}
                      height={1000}
                      loading="lazy"
                      decoding="async"
                      style={{ display: "block", width: "100%", height: "100%", objectFit: "cover" }}
                      onError={() =>
                        setFailedImageIds((previous) => {
                          if (previous.has(item.id)) return previous;
                          const next = new Set(previous);
                          next.add(item.id);
                          return next;
                        })
                      }
                    />
                    {isFeatured ? (
                      <span
                        style={{
                          position: "absolute",
                          top: 8,
                          left: 8,
                          padding: "2px 8px",
                          borderRadius: 999,
                          border: `1px solid ${meta.color}`,
                          background: "rgba(10,14,20,0.72)",
                          color: meta.color,
                          fontSize: 11,
                          fontWeight: 650,
                          letterSpacing: 0.4,
                        }}
                      >
                        {isZh ? "精选" : "Featured"}
                      </span>
                    ) : null}
                  </div>
                ) : null}

                <div style={{ display: "flex", alignItems: "flex-start", gap: 10 }}>
                  {/* Offline geometric gradient badge */}
                  <div
                    aria-hidden="true"
                    style={{
                      flex: "0 0 auto",
                      width: 40,
                      height: 40,
                      borderRadius: 10,
                      background: meta.gradient,
                      border: `1px solid ${meta.color}66`,
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "center",
                      color: "#f3f7fc",
                      boxShadow: `inset 0 0 12px ${meta.color}33`,
                    }}
                  >
                    <Icon size={19} />
                  </div>
                  <div style={{ minWidth: 0, flex: "1 1 auto", overflowWrap: "anywhere" }}>
                    <div style={{ fontSize: 14, fontWeight: 650, lineHeight: 1.25, minWidth: 0, overflowWrap: "anywhere", wordBreak: "break-word" }}>
                      {isZh ? item.titleZh : item.titleEn}
                    </div>
                    <div style={{ fontSize: 11, color: "#8b98a8", marginTop: 2, minWidth: 0, overflowWrap: "anywhere", wordBreak: "break-word" }}>
                      {isZh ? item.titleEn : item.titleZh}
                    </div>
                    {isFeatured && !showThumbnail ? (
                      <span
                        style={{
                          display: "inline-block",
                          marginTop: 6,
                          padding: "2px 8px",
                          borderRadius: 999,
                          border: `1px solid ${meta.color}`,
                          background: "rgba(10,14,20,0.72)",
                          color: meta.color,
                          fontSize: 11,
                          fontWeight: 650,
                          letterSpacing: 0.4,
                          maxWidth: "100%",
                          boxSizing: "border-box",
                          overflowWrap: "anywhere",
                        }}
                      >
                        {isZh ? "精选" : "Featured"}
                      </span>
                    ) : null}
                  </div>
                </div>

                <p style={{ margin: 0, fontSize: 12, lineHeight: 1.5, color: "#b6c1cf", minWidth: 0, maxWidth: "100%", overflowWrap: "anywhere", wordBreak: "break-word" }}>
                  {isZh ? item.descZh : item.descEn}
                </p>

                <div style={{ display: "flex", flexWrap: "wrap", gap: 5, minWidth: 0, maxWidth: "100%" }}>
                  {item.tags.map((tag) => (
                    <span key={tag} style={chipStyle}>
                      {tag}
                    </span>
                  ))}
                </div>

                <button
                  type="button"
                  onClick={() => {
                    onLoadShowcase(item.id);
                    onClose();
                  }}
                  style={{
                    marginTop: "auto",
                    alignSelf: "flex-start",
                    display: "inline-flex",
                    alignItems: "center",
                    gap: 6,
                    padding: "6px 12px",
                    borderRadius: 7,
                    border: `1px solid ${meta.color}`,
                    background: `${meta.color}1f`,
                    color: meta.color,
                    fontSize: 12,
                    fontWeight: 600,
                    cursor: "pointer",
                    maxWidth: "100%",
                    minWidth: 0,
                    boxSizing: "border-box",
                    overflowWrap: "anywhere",
                  }}
                >
                  {isZh ? "加载案例" : "Load"}
                </button>
              </article>
            );
          })}

          {filteredItems.length === 0 && (
            <div style={{ gridColumn: "1 / -1", padding: "40px 0", textAlign: "center", color: "#8b98a8", fontSize: 13 }}>
              {isZh ? "没有匹配的案例，请尝试其他关键词。" : "No showcases match your search."}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

export default ShowcaseGalleryModal;
