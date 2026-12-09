import {
  ApertureIcon,
  ArchiveIcon,
  BlocksIcon,
  BookOpenIcon,
  BoxIcon,
  BrushIcon,
  CalendarClockIcon,
  CameraIcon,
  CoinsIcon,
  CompassIcon,
  CpuIcon,
  DatabaseIcon,
  DownloadIcon,
  FeatherIcon,
  Flower2Icon,
  Gamepad2Icon,
  GaugeIcon,
  GhostIcon,
  Grid3x3Icon,
  ImageIcon,
  ListChecksIcon,
  type LucideIcon,
  MessageCircleIcon,
  MountainIcon,
  PackageIcon,
  PaletteIcon,
  PawPrintIcon,
  PuzzleIcon,
  ScrollTextIcon,
  Settings2Icon,
  ShieldIcon,
  SkullIcon,
  SlidersHorizontalIcon,
  SparklesIcon,
  SquareIcon,
  SunIcon,
  SwatchBookIcon,
  SwordsIcon,
  TextSearchIcon,
  TrainFrontIcon,
  UsersIcon,
  UtensilsIcon,
  WandSparklesIcon,
  WrenchIcon,
} from "lucide-react";
import type { ModpackLoader } from "@/lib/generated/ModpackLoader";
import type { ProjectCategory } from "@/lib/generated/ProjectCategory";
import type { ProjectKind } from "@/lib/generated/ProjectKind";
import type { ProjectSort } from "@/lib/generated/ProjectSort";

type Option<T extends string> = { value: T; label: string };

export const SORT_OPTIONS: readonly (Option<ProjectSort> & {
  icon: LucideIcon;
})[] = [
  { value: "relevance", label: "Relevance", icon: TextSearchIcon },
  { value: "downloads", label: "Downloads", icon: DownloadIcon },
  { value: "updated", label: "Recently updated", icon: CalendarClockIcon },
];

export const LOADER_OPTIONS: readonly Option<ModpackLoader>[] = [
  { value: "fabric", label: "Fabric" },
  { value: "forge", label: "Forge" },
  { value: "neoforge", label: "NeoForge" },
  { value: "quilt", label: "Quilt" },
];

export type KindOption = Option<ProjectKind> & {
  /** The kind's segment in Discover URLs. */
  slug: string;
  /** Lower-case plural for running text, such as "No mods found". */
  noun: string;
  /** Lower-case singular, such as "About this mod". */
  singular: string;
  icon: LucideIcon;
};

/** Discover's tabs, in order. */
export const KIND_OPTIONS: readonly KindOption[] = [
  {
    value: "modpack",
    slug: "modpacks",
    label: "Modpacks",
    noun: "modpacks",
    singular: "modpack",
    icon: PackageIcon,
  },
  {
    value: "mod",
    slug: "mods",
    label: "Mods",
    noun: "mods",
    singular: "mod",
    icon: BlocksIcon,
  },
  {
    value: "resourcePack",
    slug: "resource-packs",
    label: "Resource packs",
    noun: "resource packs",
    singular: "resource pack",
    icon: ImageIcon,
  },
  {
    value: "shader",
    slug: "shaders",
    label: "Shaders",
    noun: "shaders",
    singular: "shader",
    icon: SunIcon,
  },
  {
    value: "datapack",
    slug: "datapacks",
    label: "Data packs",
    noun: "data packs",
    singular: "data pack",
    icon: DatabaseIcon,
  },
];

export const KIND_BY_VALUE = new Map(
  KIND_OPTIONS.map((option) => [option.value, option]),
);

/** Kinds that target a mod loader, so the loader filter applies. */
export function kindHasLoaders(kind: ProjectKind): boolean {
  return kind === "modpack" || kind === "mod";
}

const CATEGORY_INFO: Record<
  ProjectCategory,
  { label: string; icon: LucideIcon }
> = {
  adventure: { label: "Adventure", icon: CompassIcon },
  cartoon: { label: "Cartoon", icon: BrushIcon },
  challenging: { label: "Challenging", icon: SkullIcon },
  combat: { label: "Combat", icon: SwordsIcon },
  cursed: { label: "Cursed", icon: GhostIcon },
  decoration: { label: "Decoration", icon: Flower2Icon },
  economy: { label: "Economy", icon: CoinsIcon },
  equipment: { label: "Equipment", icon: ShieldIcon },
  fantasy: { label: "Fantasy", icon: WandSparklesIcon },
  food: { label: "Food", icon: UtensilsIcon },
  gameMechanics: { label: "Game mechanics", icon: Settings2Icon },
  kitchenSink: { label: "Kitchen sink", icon: PackageIcon },
  library: { label: "Library", icon: BookOpenIcon },
  lightweight: { label: "Lightweight", icon: FeatherIcon },
  magic: { label: "Magic", icon: SparklesIcon },
  management: { label: "Management", icon: ListChecksIcon },
  minigame: { label: "Minigame", icon: Gamepad2Icon },
  mobs: { label: "Mobs", icon: PawPrintIcon },
  modded: { label: "Modded", icon: PuzzleIcon },
  multiplayer: { label: "Multiplayer", icon: UsersIcon },
  optimization: { label: "Optimization", icon: GaugeIcon },
  quests: { label: "Quests", icon: ScrollTextIcon },
  realistic: { label: "Realistic", icon: CameraIcon },
  semiRealistic: { label: "Semi-realistic", icon: ApertureIcon },
  simplistic: { label: "Simplistic", icon: SquareIcon },
  social: { label: "Social", icon: MessageCircleIcon },
  storage: { label: "Storage", icon: ArchiveIcon },
  technology: { label: "Technology", icon: CpuIcon },
  themed: { label: "Themed", icon: PaletteIcon },
  transportation: { label: "Transportation", icon: TrainFrontIcon },
  tweaks: { label: "Tweaks", icon: SlidersHorizontalIcon },
  utility: { label: "Utility", icon: WrenchIcon },
  vanillaLike: { label: "Vanilla-like", icon: BoxIcon },
  worldgen: { label: "World generation", icon: MountainIcon },
  resolution8xOrLower: { label: "8x or lower", icon: Grid3x3Icon },
  resolution16x: { label: "16x", icon: Grid3x3Icon },
  resolution32x: { label: "32x", icon: Grid3x3Icon },
  resolution48x: { label: "48x", icon: Grid3x3Icon },
  resolution64x: { label: "64x", icon: Grid3x3Icon },
  resolution128x: { label: "128x", icon: Grid3x3Icon },
  resolution256x: { label: "256x", icon: Grid3x3Icon },
  resolution512xOrHigher: { label: "512x or higher", icon: SwatchBookIcon },
};

const MOD_CATEGORIES: readonly ProjectCategory[] = [
  "adventure",
  "cursed",
  "decoration",
  "economy",
  "equipment",
  "food",
  "gameMechanics",
  "library",
  "magic",
  "management",
  "minigame",
  "mobs",
  "optimization",
  "social",
  "storage",
  "technology",
  "transportation",
  "utility",
  "worldgen",
];

/** Each kind's categories in sidebar order; mirrors `ProjectKind::categories` in the core. */
const KIND_CATEGORIES: Record<ProjectKind, readonly ProjectCategory[]> = {
  modpack: [
    "adventure",
    "challenging",
    "combat",
    "kitchenSink",
    "lightweight",
    "magic",
    "multiplayer",
    "optimization",
    "quests",
    "technology",
  ],
  mod: MOD_CATEGORIES,
  datapack: MOD_CATEGORIES,
  resourcePack: [
    "combat",
    "cursed",
    "decoration",
    "modded",
    "realistic",
    "simplistic",
    "themed",
    "tweaks",
    "utility",
    "vanillaLike",
    "resolution8xOrLower",
    "resolution16x",
    "resolution32x",
    "resolution48x",
    "resolution64x",
    "resolution128x",
    "resolution256x",
    "resolution512xOrHigher",
  ],
  shader: [
    "cartoon",
    "cursed",
    "fantasy",
    "realistic",
    "semiRealistic",
    "vanillaLike",
  ],
};

export type CategoryOption = Option<ProjectCategory> & { icon: LucideIcon };

/** Label and icon of each shared category, for tags outside the sidebar. */
export const CATEGORY_BY_VALUE: ReadonlyMap<ProjectCategory, CategoryOption> =
  new Map(
    (Object.keys(CATEGORY_INFO) as ProjectCategory[]).map((value) => [
      value,
      { value, ...CATEGORY_INFO[value] },
    ]),
  );

/** Every shared category, whatever its kind. */
export const ALL_CATEGORIES: readonly ProjectCategory[] = [
  ...CATEGORY_BY_VALUE.keys(),
];

/** The categories a search of `kind` can be narrowed to, in sidebar order. */
export function categoryOptions(kind: ProjectKind): CategoryOption[] {
  return KIND_CATEGORIES[kind].flatMap((value) => {
    const option = CATEGORY_BY_VALUE.get(value);
    return option ? [option] : [];
  });
}

/** Whether `category` is a texture resolution, listed apart from the others. */
export function isResolution(category: ProjectCategory): boolean {
  return category.startsWith("resolution");
}

export const LOADER_LABELS = new Map(
  LOADER_OPTIONS.map((option) => [option.value, option.label]),
);
