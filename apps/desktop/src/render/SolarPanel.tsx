import { clock, position, seasonDate, type Solar } from "./solar";
import { RenderNumber } from "./RenderNumber";

const cities = [
  ["北京", "Beijing", 39.9, 116.4, 8],
  ["上海", "Shanghai", 31.23, 121.47, 8],
  ["香港", "Hong Kong", 22.32, 114.17, 8],
  ["东京", "Tokyo", 35.68, 139.69, 9],
  ["伦敦", "London", 51.51, -0.13, 0],
  ["纽约", "New York", 40.71, -74.01, -5],
] as const;
const site = ([, , latitude, longitude, utc]: (typeof cities)[number]) => ({ latitude, longitude, utc });

export function SolarPanel({
  zh,
  value,
  change,
}: {
  zh: boolean;
  value?: Solar;
  change: (s?: Solar) => void;
}) {
  const s = value ?? {
    ...site(cities[0]),
    north: 0,
    minutes: 720,
    date: seasonDate(new Date().getFullYear(), 1, 8),
  };
  const t = (cn: string, en: string) => (zh ? cn : en);
  const { altitude, bearing } = position(s);
  const edit = (p: Partial<Solar>) => change({ ...s, ...p });
  const field = (
    key: "longitude" | "latitude" | "north" | "utc",
    label: string,
    min: number,
    max: number,
    step = 0.1,
  ) => (
    <RenderNumber
      {...{ zh, label, min, max, step }}
      value={s[key]}
      initial={key === "utc" ? 8 : 0}
      change={(v) => edit({ [key]: v })}
    />
  );
  return (
    <>
      <label>
        <input type="checkbox" checked={!!value} onChange={(e) => change(e.target.checked ? s : undefined)} />
        {t("物理日照", "Physical sun")}
      </label>
      {value && (
        <>
          <select
            aria-label={t("城市", "City")}
            value={cities.findIndex((c) => c[2] === s.latitude && c[3] === s.longitude)}
            onChange={(e) => {
              const chosen = cities[+e.target.value];
              if (chosen) edit(site(chosen));
            }}
          >
            <option value="-1" disabled>
              {t("自定义", "Custom")}
            </option>
            {cities.map((c, i) => (
              <option key={i} value={i}>
                {c[zh ? 0 : 1]}
              </option>
            ))}
          </select>
          {field("latitude", t("纬度 °N", "Latitude °N"), -90, 90)}
          {field("longitude", t("经度 °E", "Longitude °E"), -180, 180)}
          {field("utc", t("UTC 时差（含夏令时）", "UTC offset incl. DST"), -12, 14, 0.25)}
          {field("north", t("真北（+Y 顺时针 °）", "North ° CW from +Y"), -180, 180, 1)}
          <label>
            {t("日期", "Date")}{" "}
            <input
              type="date"
              min="1900-01-01"
              max="2100-12-31"
              value={s.date}
              onChange={(e) => {
                if (e.target.value && e.target.validity.valid) edit({ date: e.target.value });
              }}
            />
          </label>
          <div className="tr-seasons">
            {(zh ? ["春分", "夏至", "秋分", "冬至"] : ["Mar equinox", "Jun solstice", "Sep equinox", "Dec solstice"]).map((name, i) => (
              <button
                type="button"
                key={name}
                onClick={() => {
                  const year = Number(s.date.slice(0, 4));
                  if (Number.isInteger(year) && year >= 1900 && year <= 2100) {
                    edit({ date: seasonDate(year, i, s.utc) });
                  }
                }}
              >
                {name}
              </button>
            ))}
          </div>
          <label>
            {t("当地时间", "Local time")} {clock(s.minutes)}
            <input
              type="range"
              min={0}
              max={1439}
              value={s.minutes}
              onChange={(e) => {
                const next = +e.target.value;
                if (Number.isFinite(next)) edit({ minutes: Math.max(0, Math.min(1439, next)) });
              }}
            />
          </label>
          <small>
            {t("高度", "Alt")} {Number.isFinite(altitude) ? altitude.toFixed(1) : "–"}° · {t("方位", "Az")} {Number.isFinite(bearing) ? bearing.toFixed(1) : "–"}°{" "}
            {Number.isFinite(altitude) && altitude <= 0 && t("无直射", "Sun below horizon")}
          </small>
        </>
      )}
    </>
  );
}
