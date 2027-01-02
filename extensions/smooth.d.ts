// What `import { … } from "smooth"` gives. Put this file beside your script and an editor knows all of it:
// /// <reference path="../smooth.d.ts" />

declare module "smooth" {
  // ---- Views -----------------------------------------------------------------------------------------------------------

  /** Something to show. Pieces are made by the functions below and never changed afterwards. */
  export interface Piece {
    readonly type: string;
  }
  /** Whatever can stand in a view. Nothing at all, `false` and an empty text are left out, and lists are unfolded. */
  export type Child = Piece | string | number | boolean | null | undefined | Child[];

  /** An island in the bar, with the id it has in extension.toml. */
  export function island(id: string, make: () => Child): void;
  /** What opens when the island of this name is clicked. */
  export function panel(id: string, make: () => Child): void;
  /** A view of Smooth that is drawn by the extension from now on. Needs `[[replace]]`. */
  export function replace(view: "switcher", make: (data: Switcher) => Child): void;
  export function replace(view: "home" | "player" | "calendar" | "weather", make: () => Child): void;
  /** Results for the search in Start. Gets what was typed, without the prefix. */
  export function search(find: (text: string) => Hit[] | Promise<Hit[]>): void;

  export interface Hit {
    title: string;
    sub?: string;
    icon?: Glyph;
    /** Instead of an icon: an emoji or up to three letters. */
    mark?: string;
    /** What Enter does, in a word. */
    action?: string;
    /** What happens when it is chosen: one of these. */
    onClick?: () => void;
    copy?: string;
    open?: string;
  }

  // ---- Pieces ----------------------------------------------------------------------------------------------------------

  /** A colour by what it is for, so that it fits every theme, or one like `#ff8800`. `@0.4` makes either of them fainter. */
  export type Color = Role | `${Role}@${number}` | `#${string}`;
  export type Role = "text" | "dim" | "faint" | "accent" | "on-accent" | "good" | "warn" | "bad" | "card" | "track";
  /** By name, or as its number in the font Segoe Fluent Icons: `"e768"`. */
  export type Glyph = GlyphName | (string & {});
  export type GlyphName =
    | "add" | "apps" | "back" | "battery" | "bell" | "bluetooth" | "bolt" | "brush" | "calculator" | "calendar" | "camera"
    | "check" | "clock" | "close" | "code" | "copy" | "cpu" | "delete" | "disk" | "down" | "download" | "edit" | "file"
    | "folder" | "gamepad" | "globe" | "headphones" | "heart" | "hide" | "home" | "info" | "key" | "keyboard" | "leaf" | "left"
    | "link" | "lock" | "mail" | "memory" | "message" | "microphone" | "moon" | "more" | "mouse" | "music" | "mute" | "network"
    | "next" | "pause" | "person" | "phone" | "picture" | "pin" | "place" | "play" | "power" | "previous" | "refresh" | "right"
    | "screen" | "search" | "settings" | "shield" | "sliders" | "speed" | "star" | "stop" | "sun" | "timer" | "up" | "volume"
    | "warning";
  export type Weight = "light" | "regular" | "semibold" | "bold";
  export type Align = "start" | "center" | "end";

  /** What every piece can have. Lengths are in pixels of a screen at 100 %. */
  export interface Props {
    /** Stays the same while the rest changes, so that Smooth knows it again: what is typed stays in its field. */
    key?: string;
    /** For screen readers, and in a bubble under the pointer. */
    label?: string;
    width?: number;
    height?: number;
    /** The share of what is left over in a row or a column. */
    grow?: number;
    background?: Color;
    radius?: number;
    onClick?: () => void;
    /** A click goes to this window. The chosen one in the switcher gets the frame. Needs `windows = true`. */
    window?: number;
    /** It has the frame that glides from one chosen thing to the next. */
    chosen?: boolean;
  }
  export interface BoxProps extends Props {
    gap?: number;
    pad?: number;
    align?: Align;
    justify?: Align | "between";
  }
  export interface TextProps extends Props {
    size?: number;
    weight?: Weight;
    color?: Color;
    align?: Align;
    /** How many lines it may take. One without it. */
    lines?: number;
  }
  interface Box<P> {
    (props: P, ...children: Child[]): Piece;
    (...children: Child[]): Piece;
  }
  export const Column: Box<BoxProps>;
  export const Row: Box<BoxProps>;
  export const Grid: Box<BoxProps & { columns?: number }>;
  export const Card: Box<BoxProps>;
  /** The part of a panel that scrolls. There is one in a panel; without it all of the panel scrolls when it is too tall. */
  export const Scroll: Box<BoxProps>;
  /** A line in a list, with what it holds at its end. */
  export const ListRow: Box<BoxProps & { text: string; sub?: string; icon?: Glyph; color?: Color; size?: number; weight?: Weight }>;

  export function Text(text: string | number, props?: TextProps): Piece;
  export function Heading(text: string | number, props?: TextProps): Piece;
  export function Badge(text: string | number, props?: TextProps): Piece;
  export function Icon(icon: Glyph, props?: Props & { size?: number; color?: Color }): Piece;
  /** The icon of a program, by the `app` of a window. */
  export function AppIcon(app: string, props?: Props & { size?: number }): Piece;
  /** A picture in the folder of the extension. */
  export function Image(file: string, props?: Props & { size?: number }): Piece;
  export function Button(text: string, onClick: () => void): Piece;
  export function Button(text: string, props: Props & { icon?: Glyph; look?: "primary" | "normal" | "quiet" }): Piece;
  export function IconButton(icon: Glyph, onClick: () => void): Piece;
  export function IconButton(icon: Glyph, props: Props & { size?: number; color?: Color }): Piece;
  export function Toggle(props: Props & { on: boolean; text?: string; onChange: (on: boolean) => void }): Piece;
  /** From 0 to 1. */
  export function Slider(props: Props & { value: number; icon?: Glyph; onChange: (value: number) => void }): Piece;
  export function Field(props: Props & { text?: string; placeholder?: string; icon?: Glyph; size?: number; onChange?: (text: string) => void; onSubmit?: (text: string) => void }): Piece;
  export function Segments(props: Props & { items: (string | number)[]; chosen: string | number; onChange: (index: number) => void }): Piece;
  export function Divider(props?: Props & { color?: Color }): Piece;
  /** Takes what is left over, or as much as it is told. */
  export function Spacer(props?: Props): Piece;
  /** From 0 to 1. */
  export function Progress(value: number, props?: Props & { color?: Color }): Piece;
  /** From 0 to 1. */
  export function Ring(value: number, props?: Props & { size?: number; color?: Color; text?: string; icon?: Glyph }): Piece;
  /** Up to 1000 values, the oldest first. Between 0 and 1 they are parts of the height, and otherwise the highest one is the top. */
  export function Chart(values: number[], props?: Props & { color?: Color }): Piece;
  /** The live picture of a window. Needs `windows = true`. */
  export function WindowPicture(window: number, props?: Props): Piece;
  export function Empty(icon: Glyph, text: string, sub?: string): Piece;
  /** Drawn by hand, counted from the upper left corner. */
  export function Canvas(width: number, height: number, draw: (pen: Pen) => void, props?: Props): Piece;

  export interface Pen {
    line(x1: number, y1: number, x2: number, y2: number, color?: Color, width?: number): void;
    /** Filled, or an outline if it has a width. */
    rect(x: number, y: number, w: number, h: number, color?: Color, more?: { radius?: number; width?: number }): void;
    circle(x: number, y: number, r: number, color?: Color, more?: { width?: number }): void;
    /** Between two angles in degrees, clockwise from the top. */
    arc(x: number, y: number, r: number, from: number, to: number, color?: Color, width?: number): void;
    /** A filled shape with these corners. */
    shape(points: [number, number][], color?: Color): void;
    /** `y` is the middle of the line. */
    text(x: number, y: number, text: string | number, color?: Color, more?: { size?: number; weight?: Weight; align?: Align }): void;
  }

  // ---- What it knows ---------------------------------------------------------------------------------------------------
  // All of these stay the same objects and change by themselves. Views are drawn again when they do.

  /** What the user has chosen, by the keys in extension.toml. A secret is only told as `true` or `false`. */
  export const settings: Record<string, any>;
  /** `upright`: the bar is at the left or the right, so an island there has little width. */
  export const theme: { readonly dark: boolean; readonly upright: boolean };
  /** `cpu` and `memory` from 0 to 1, `down` and `up` in bytes a second. Needs `system = true`. */
  export const system: { readonly cpu?: number; readonly memory?: number; readonly down?: number; readonly up?: number };
  /** The song that plays. Needs `media = true`. */
  export const media: {
    readonly title?: string;
    readonly artist?: string;
    readonly playing?: boolean;
    /** In seconds, as it was at the moment `at`, in the milliseconds of `Date.now()`. */
    readonly position?: number;
    readonly length?: number;
    readonly at?: number;
    playPause(): void;
    next(): void;
    previous(): void;
  };
  export interface Window {
    id: number;
    title: string;
    /** Which program it belongs to, for `AppIcon`, and what that is called. */
    app: string;
    name: string;
    active: boolean;
    minimized: boolean;
  }
  /** The open windows, the last used ones first. Needs `windows = true`. */
  export const windows: readonly Window[];
  /** What a view in the place of Alt+Tab is made from. Smooth keeps the keys. */
  export interface Switcher {
    /** The most it can take of the screen: width and height. */
    room: [number, number];
    windows: Window[];
    /** Which of them is chosen. */
    selected: number;
    /** What has been typed to find one. */
    query: string;
  }
  /** The language of Smooth, like `pl`, and its version. */
  export const about: { readonly locale: string; readonly version: string };

  /** Be told when one of these has changed, to do something else than to draw. */
  export function on(topic: "settings" | "theme" | "system" | "media" | "windows", f: () => void): void;

  // ---- What it can do --------------------------------------------------------------------------------------------------

  /** Call this now and then again and again, but only while something of the extension can be seen, unless `always` is set. */
  export function every(ms: number, f: () => unknown, options?: { always?: boolean }): number;
  /** Small things to remember until the next start, 64 KB together. */
  export const storage: {
    get<T = any>(key: string, otherwise?: T): T;
    set(key: string, value: unknown): void;
    delete(key: string): void;
  };
  /** Open an address in the browser. Only right after a click. */
  export function open(url: string): void;
  /** Put a text on the clipboard. Only right after a click. */
  export function copy(text: string): void;
  /** Close what is open. */
  export function close(): void;
  /** A value below HKEY_CURRENT_USER; `null` if there is none. Needs its key in `registry`. */
  export function registry(path: string, name?: string): Promise<string | number | null>;
  /** To a window, or away with it. Only right after a click. Needs `windows = true`. */
  export function focus(window: number): void;
  export function closeWindow(window: number): void;
  export function minimize(window: number): void;
}

/** As in a browser, for texts. The places it may ask are in extension.toml. `{secret:key}` in a header becomes what the user has typed in. */
declare function fetch(
  url: string,
  options?: { method?: string; headers?: Record<string, string>; body?: string },
): Promise<{ status: number; ok: boolean; url: string; headers: { get(name: string): string | null }; text(): Promise<string>; json(): Promise<any> }>;
declare function setTimeout(f: (...args: any[]) => void, ms?: number, ...args: any[]): number;
declare function setInterval(f: (...args: any[]) => void, ms?: number, ...args: any[]): number;
declare function clearTimeout(id: number): void;
declare function clearInterval(id: number): void;
/** Shown in the settings of Smooth, below the extension. */
declare const console: Record<"log" | "info" | "debug" | "warn" | "error", (...what: unknown[]) => void>;
