import type { KeyOrbitTheme } from "./types/models";

export type Rgb = readonly [number, number, number];
export type GlyphPalette = Record<"highlight" | "ink" | "base" | "halo", readonly [Rgb, Rgb]>;

export type KeyOrbitThemePreset = {
  id: KeyOrbitTheme;
  name: string;
  subtitle: string;
  text: GlyphPalette;
  textGlint: string;
  modifier: GlyphPalette;
  modifierGlint: string;
  mistRear: { tint: string; highlight: string };
  mistFront: { tint: string; highlight: string };
  wakeText: { line: string; halo: string };
  wakeModifier: { line: string; halo: string };
  trailText: { head: string; mid: string };
  trailModifier: { head: string; mid: string };
  modifierRing: {
    border: string;
    inset: string;
    glow: string;
    sweepHead: string;
    sweepTail: string;
  };
  preview: {
    textGradient: string;
    modColor: string;
    ringColor: string;
    accentColor: string;
    glowColor: string;
  };
};

export const DEFAULT_KEY_ORBIT_THEME: KeyOrbitTheme = "gold";

export const KEY_ORBIT_THEMES: readonly KeyOrbitThemePreset[] = [
  {
    id: "gold",
    name: "流金星银",
    subtitle: "香槟金 · 淡紫环",
    text: {
      highlight: [[239, 244, 252], [255, 250, 234]],
      ink: [[182, 194, 214], [240, 221, 184]],
      base: [[106, 122, 146], [176, 138, 90]],
      halo: [[148, 167, 199], [227, 184, 124]],
    },
    textGlint: "#fffdf4",
    modifier: {
      highlight: [[236, 241, 255], [249, 245, 255]],
      ink: [[176, 194, 232], [224, 216, 250]],
      base: [[104, 121, 166], [146, 134, 198]],
      halo: [[135, 160, 214], [179, 159, 235]],
    },
    modifierGlint: "#fcfaff",
    mistRear: { tint: "#a5afc2", highlight: "#d6dbea" },
    mistFront: { tint: "#c5a47c", highlight: "#efe0c2" },
    wakeText: { line: "rgba(249, 230, 193, 0.81)", halo: "rgba(205, 163, 105, 0.42)" },
    wakeModifier: { line: "rgba(224, 214, 255, 0.85)", halo: "rgba(155, 141, 213, 0.46)" },
    trailText: { head: "#fae3b8", mid: "#d8ac70" },
    trailModifier: { head: "#e8e0ff", mid: "#a799e3" },
    modifierRing: {
      border: "rgba(212, 202, 250, 0.56)",
      inset: "rgba(216, 208, 255, 0.22)",
      glow: "rgba(132, 118, 204, 0.34)",
      sweepHead: "rgba(252, 250, 255, 0.96)",
      sweepTail: "rgba(216, 204, 255, 0.54)",
    },
    preview: {
      textGradient: "linear-gradient(135deg, #fff6df, #e8c78a)",
      modColor: "#dfd6ff",
      ringColor: "rgba(212, 202, 250, 0.72)",
      accentColor: "#e6c385",
      glowColor: "rgba(227, 184, 124, 0.26)",
    },
  },
  {
    id: "jade",
    name: "青玉琉璃",
    subtitle: "青瓷玉 · 暖金环",
    text: {
      highlight: [[226, 250, 245], [242, 255, 250]],
      ink: [[154, 216, 204], [168, 242, 222]],
      base: [[74, 148, 138], [78, 186, 162]],
      halo: [[104, 196, 184], [116, 236, 206]],
    },
    textGlint: "#f2fffb",
    modifier: {
      highlight: [[255, 248, 228], [255, 252, 238]],
      ink: [[232, 208, 154], [252, 228, 168]],
      base: [[164, 132, 76], [206, 166, 94]],
      halo: [[214, 176, 104], [246, 208, 128]],
    },
    modifierGlint: "#fffdf0",
    mistRear: { tint: "#7cbab2", highlight: "#c2ede6" },
    mistFront: { tint: "#6fd0b8", highlight: "#cffbf0" },
    wakeText: { line: "rgba(196, 252, 236, 0.84)", halo: "rgba(92, 206, 182, 0.44)" },
    wakeModifier: { line: "rgba(255, 236, 186, 0.86)", halo: "rgba(218, 176, 98, 0.46)" },
    trailText: { head: "#c8fff0", mid: "#62cdb6" },
    trailModifier: { head: "#ffecb8", mid: "#dfb263" },
    modifierRing: {
      border: "rgba(248, 224, 164, 0.58)",
      inset: "rgba(255, 238, 192, 0.24)",
      glow: "rgba(214, 174, 96, 0.36)",
      sweepHead: "rgba(255, 253, 240, 0.96)",
      sweepTail: "rgba(248, 220, 152, 0.56)",
    },
    preview: {
      textGradient: "linear-gradient(135deg, #eafff9, #7ae4cb)",
      modColor: "#fce5a8",
      ringColor: "rgba(248, 224, 164, 0.74)",
      accentColor: "#7ce5cc",
      glowColor: "rgba(116, 236, 206, 0.24)",
    },
  },
  {
    id: "frost",
    name: "霜雪星冰",
    subtitle: "月霜白 · 冰蓝环",
    text: {
      highlight: [[232, 244, 255], [250, 253, 255]],
      ink: [[172, 206, 238], [220, 240, 255]],
      base: [[92, 136, 184], [132, 184, 232]],
      halo: [[126, 178, 228], [156, 216, 255]],
    },
    textGlint: "#ffffff",
    modifier: {
      highlight: [[234, 242, 255], [244, 248, 255]],
      ink: [[168, 200, 255], [198, 220, 255]],
      base: [[96, 136, 216], [122, 164, 242]],
      halo: [[126, 166, 242], [146, 196, 255]],
    },
    modifierGlint: "#f6fbff",
    mistRear: { tint: "#8eaec9", highlight: "#d0e4f7" },
    mistFront: { tint: "#92c6f2", highlight: "#e2f2ff" },
    wakeText: { line: "rgba(222, 244, 255, 0.86)", halo: "rgba(118, 184, 240, 0.44)" },
    wakeModifier: { line: "rgba(202, 224, 255, 0.88)", halo: "rgba(116, 162, 244, 0.46)" },
    trailText: { head: "#e0f4ff", mid: "#7bbdf2" },
    trailModifier: { head: "#d4e6ff", mid: "#7eaaf5" },
    modifierRing: {
      border: "rgba(176, 214, 255, 0.6)",
      inset: "rgba(206, 232, 255, 0.26)",
      glow: "rgba(104, 168, 242, 0.38)",
      sweepHead: "rgba(252, 254, 255, 0.98)",
      sweepTail: "rgba(164, 212, 255, 0.58)",
    },
    preview: {
      textGradient: "linear-gradient(135deg, #ffffff, #a6d5ff)",
      modColor: "#c8e0ff",
      ringColor: "rgba(176, 214, 255, 0.74)",
      accentColor: "#98d0ff",
      glowColor: "rgba(146, 196, 255, 0.24)",
    },
  },
  {
    id: "crimson",
    name: "绯霞鎏金",
    subtitle: "落日霞 · 绯玫环",
    text: {
      highlight: [[255, 232, 226], [255, 244, 230]],
      ink: [[228, 170, 158], [255, 196, 154]],
      base: [[158, 92, 88], [218, 112, 84]],
      halo: [[214, 132, 118], [248, 156, 112]],
    },
    textGlint: "#fff6ec",
    modifier: {
      highlight: [[255, 236, 246], [255, 244, 250]],
      ink: [[236, 174, 208], [252, 196, 226]],
      base: [[172, 96, 142], [208, 116, 168]],
      halo: [[216, 126, 176], [246, 148, 202]],
    },
    modifierGlint: "#fff4fa",
    mistRear: { tint: "#c99694", highlight: "#f0cdc8" },
    mistFront: { tint: "#e49d7a", highlight: "#ffe0c4" },
    wakeText: { line: "rgba(255, 216, 184, 0.85)", halo: "rgba(232, 128, 92, 0.44)" },
    wakeModifier: { line: "rgba(255, 208, 232, 0.86)", halo: "rgba(222, 114, 168, 0.46)" },
    trailText: { head: "#ffd8ba", mid: "#e89268" },
    trailModifier: { head: "#ffd4ea", mid: "#df86b8" },
    modifierRing: {
      border: "rgba(250, 186, 218, 0.58)",
      inset: "rgba(255, 206, 232, 0.24)",
      glow: "rgba(218, 108, 162, 0.36)",
      sweepHead: "rgba(255, 248, 252, 0.96)",
      sweepTail: "rgba(250, 178, 214, 0.56)",
    },
    preview: {
      textGradient: "linear-gradient(135deg, #fff1e2, #ffaa7c)",
      modColor: "#ffc7e4",
      ringColor: "rgba(250, 186, 218, 0.74)",
      accentColor: "#ffad82",
      glowColor: "rgba(248, 156, 112, 0.26)",
    },
  },
  {
    id: "aurora",
    name: "星渊极光",
    subtitle: "星渊紫 · 极光青",
    text: {
      highlight: [[242, 232, 255], [252, 244, 255]],
      ink: [[196, 168, 242], [222, 192, 255]],
      base: [[122, 94, 186], [152, 108, 236]],
      halo: [[156, 124, 224], [188, 142, 255]],
    },
    textGlint: "#fdf6ff",
    modifier: {
      highlight: [[226, 252, 255], [240, 254, 255]],
      ink: [[142, 232, 246], [164, 246, 255]],
      base: [[62, 164, 192], [76, 198, 224]],
      halo: [[92, 206, 228], [112, 238, 255]],
    },
    modifierGlint: "#f0feff",
    mistRear: { tint: "#9c86c8", highlight: "#d9cbf5" },
    mistFront: { tint: "#b48ee8", highlight: "#ebd8ff" },
    wakeText: { line: "rgba(232, 210, 255, 0.86)", halo: "rgba(166, 118, 242, 0.46)" },
    wakeModifier: { line: "rgba(182, 248, 255, 0.88)", halo: "rgba(82, 208, 232, 0.48)" },
    trailText: { head: "#ead6ff", mid: "#b684f2" },
    trailModifier: { head: "#c8fbff", mid: "#5cd4e8" },
    modifierRing: {
      border: "rgba(148, 238, 252, 0.6)",
      inset: "rgba(176, 246, 255, 0.26)",
      glow: "rgba(76, 198, 224, 0.38)",
      sweepHead: "rgba(244, 254, 255, 0.98)",
      sweepTail: "rgba(136, 234, 252, 0.58)",
    },
    preview: {
      textGradient: "linear-gradient(135deg, #f8eaff, #c392ff)",
      modColor: "#9ef5ff",
      ringColor: "rgba(148, 238, 252, 0.74)",
      accentColor: "#c696ff",
      glowColor: "rgba(188, 142, 255, 0.26)",
    },
  },
];

export function getKeyOrbitTheme(theme?: string | null): KeyOrbitThemePreset {
  return KEY_ORBIT_THEMES.find((preset) => preset.id === theme) ?? KEY_ORBIT_THEMES[0];
}
