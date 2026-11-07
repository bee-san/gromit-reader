/**
 * This sitting's reading: active time, characters read and pop-ups opened.
 * Time only counts while the window is visible and you have done something
 * (turned a page, pressed a key, moved the mouse) in the last five minutes.
 */
const IDLE_MS = 5 * 60_000;
/** A page shown for less than this was flicked past, not read. */
const READ_MS = 1500;

export class ReadingSession {
  activeMs = $state(0);
  chars = $state(0);
  popups = $state(0);
  #lastInput = Date.now();
  #timer: ReturnType<typeof setInterval> | undefined;

  start() {
    this.#lastInput = Date.now();
    this.#timer ??= setInterval(() => {
      if (document.visibilityState === "visible" && Date.now() - this.#lastInput < IDLE_MS) this.activeMs += 1000;
    }, 1000);
  }

  stop() {
    clearInterval(this.#timer);
    this.#timer = undefined;
  }

  /** You did something: the session is not idle. */
  touch() {
    this.#lastInput = Date.now();
  }

  pageRead(chars: number, shownMs: number) {
    if (shownMs >= READ_MS) this.chars += chars;
  }

  /** Characters per hour this session, once there is a minute of reading to go on. */
  get charsPerHour(): number | null {
    return this.activeMs >= 60_000 && this.chars > 0 ? this.chars / (this.activeMs / 3_600_000) : null;
  }
}
