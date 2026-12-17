// shortcut: hand-written mirror of showcore-model / showcore-protocol. Generate with ts-rs or specta
// once these types change often (ARCHITECTURE.md 8.1).
export type PassageRef = {
  book: number;
  chapter: number;
  /// `end` 65535 runs to the end of the chapter; `end_chapter` is set when the range crosses chapters.
  verses: { start: number; end: number; end_chapter?: number } | null;
};

export type MediaKind = "image" | "video" | "audio" | "youtube" | "web" | "screen";
export type Align = "left" | "center" | "right";
/** Position and size are per-mille of the screen; `size` is per-mille of the screen height. */
export type SlideBox = { text: string; x: number; y: number; w: number; h: number; size: number; color?: string; align: Align; bold?: boolean; italic?: boolean };
export type DeckSlide = { text: string; image?: string; color?: string; boxes?: SlideBox[] };
export type ServiceItem =
  & (
    | { kind: "song"; id: number; title: string }
    | ({ kind: "passage" } & PassageRef)
    | { kind: "media"; title: string; media: MediaKind; src: string }
    | { kind: "deck"; title: string; slides: DeckSlide[] }
  )
  & { theme?: number; verses_per_slide?: number; translation?: string; notes?: string };
export type Service = { name: string; items: ServiceItem[] };

export type OnScreen = { kind: "blank" } | { kind: "item"; index: number } | ({ kind: "passage" } & PassageRef) | { kind: "countdown"; ends_at_ms: number } | ({ kind: "timer" } & Timer);
export type Timer = { up: boolean; total_ms: number; started_at_ms: number; paused_ms: number | null };
export type LiveState = { on_screen: OnScreen; slide: number };

export type Command =
  | { type: "set_service" } & Service
  | ({ type: "add_item" } & ServiceItem)
  | { type: "remove_item"; index: number }
  | { type: "move_item"; from: number; to: number }
  | { type: "set_item_theme"; index: number; theme: number | null }
  | { type: "clear_service" }
  | { type: "undo" }
  | { type: "set_item_translation"; index: number; translation: string | null }
  | { type: "set_item_notes"; index: number; notes: string }
  | { type: "set_deck"; index: number; title: string; slides: DeckSlide[] }
  | { type: "rename_song"; id: number; title: string }
  | { type: "goto"; index: number }
  | { type: "goto_slide"; slide: number }
  | { type: "next" }
  | { type: "prev" }
  | { type: "clear" }
  | ({ type: "show_passage" } & PassageRef)
  | { type: "show_countdown"; ends_at_ms: number }
  | ({ type: "show_timer" } & Timer);

export type Run = { text: string; color: string | null };
export type FrameLine = { number: number | null; text: string; runs?: Run[] };
export type Background = { kind: "color" | "image" | "video"; value: string };
export type Theme = { name: string; font: string; text_color: string; background: Background; dim: number; text_size: number };
export type FrameBlock = { title: string; lines: FrameLine[] };
export type Stroke = { color: string; width: number; points: [number, number][] };

export type Frame = {
  title: string | null;
  lines: FrameLine[];
  theme: Theme;
  countdown_to: number | null;
  alert: string | null;
  ink: Stroke[];
  lower_third: boolean;
  transparent: boolean;
  second: FrameBlock | null;
  media: { kind: MediaKind; src: string; paused: boolean; seq: number } | null;
  boxes: SlideBox[];
  fill: string | null;
  timer: Timer | null;
  poll: { question: string; options: [string, number][] } | null;
};
export type Backdrop = { kind: "theme" } | { kind: "green" } | { kind: "transparent" } | { kind: "color"; value: string };
export type Look = {
  lower_third: boolean;
  backdrop: Backdrop;
  second_translation: string | null;
  short_book_names: boolean;
  hide_version: boolean;
  upper_songs: boolean;
  hide_song_translation: boolean;
};
export type ThemeEntry = { id: number; theme: Theme };
export type ServiceEntry = { id: number; name: string; items: number };
export type ServiceList = { services: ServiceEntry[]; current: number | null };
export type ThemeList = { themes: ThemeEntry[]; active: number };

export type Snapshot = {
  service: Service;
  live: LiveState;
  labels: string[];
  frame: Frame;
  slides: SlideSummary[];
  verses_per_slide: number;
  slide_count: number;
  missing_text: boolean;
  undo_depth: number;
  look: Look;
  next_up: string | null;
};

export type ParsedReference = { passage: PassageRef; label: string };

export type VerseHit = { passage: PassageRef; label: string; text: string };

export type Translations = { names: string[]; active: string };

export type SongHit = { id: number; title: string; snippet: string };

export type SongSummary = { id: number; title: string };

export type Song = { title: string; lyrics: string; translation: string; text_size: number };

/** One cell of the slide strip: a verse number or song section name, and its text. */
export type SlideSummary = { label: string; text: string; second: string };
