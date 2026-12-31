import { setHdri, useWeatherSettings } from "../viewport/hdri";

export const skies = [
  ["kloppenheim_06", "克洛彭海姆 · 日光", "Kloppenheim · Daylight"],
  ["venice_sunset", "威尼斯 · 日落", "Venice · Sunset"],
  ["studio_small_08", "摄影棚 · 柔光", "Studio · Softbox"],
  ["kloofendal_overcast_puresky", "冷白阴天", "Kloofendal · Overcast"],
  ["qwantani_dusk_1_puresky", "蓝调黄昏", "Qwantani · Dusk"],
  ["kloppenheim_03_puresky", "晴朗午后", "Kloppenheim · Afternoon"],
  ["", "原有灯光", "Original lighting"],
];

export function RenderSky({ zh, sky, visible }: { zh: boolean; sky: string; visible: boolean }) {
  const weather=useWeatherSettings();
  return <>
    <label>HDRI
      <select value={sky} onChange={e => setHdri({ sky: e.target.value, visible })}>
        {skies.map(([id, cn, en]) => <option key={id} value={id}>{zh ? cn : en}</option>)}
      </select>
    </label>
    {(sky||weather.enabled) && <label>
      <input type="checkbox" checked={visible}
        onChange={e => setHdri({ sky, visible: e.target.checked })} />
      {zh ? "显示天空背景" : "Show sky background"}
    </label>}
  </>;
}
