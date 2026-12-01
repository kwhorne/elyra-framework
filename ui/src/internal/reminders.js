// A reminder's quick times (RFC 0095), by the user's own clock: "tomorrow
// morning" is 09:00 where they are. Each takes `now` (a Date) and answers
// unix seconds.

const MORNING = 9;
const secs = (d) => Math.floor(d.getTime() / 1000);

/** Three hours on, at the top of the hour. */
export function laterToday(now = new Date()) {
  const d = new Date(now.getTime() + 3 * 3600 * 1000);
  if (d.getMinutes() || d.getSeconds() || d.getMilliseconds()) d.setHours(d.getHours() + 1, 0, 0, 0);
  return secs(d);
}

/** Tomorrow at 09:00. */
export function tomorrowMorning(now = new Date()) {
  const d = new Date(now);
  d.setDate(d.getDate() + 1);
  d.setHours(MORNING, 0, 0, 0);
  return secs(d);
}

/** The next Monday (never today) at 09:00. */
export function nextMonday(now = new Date()) {
  const d = new Date(now);
  const ahead = ((8 - d.getDay()) % 7) || 7;
  d.setDate(d.getDate() + ahead);
  d.setHours(MORNING, 0, 0, 0);
  return secs(d);
}

/** A week from today at 09:00. */
export function inAWeek(now = new Date()) {
  const d = new Date(now);
  d.setDate(d.getDate() + 7);
  d.setHours(MORNING, 0, 0, 0);
  return secs(d);
}

/** An hour on. */
export function anHour(now = new Date()) {
  return secs(now) + 3600;
}

/** `<input type="datetime-local">`'s value, local, as unix seconds; null when empty. */
export function fromLocalInput(value) {
  if (!value) return null;
  const t = new Date(value).getTime();
  return Number.isNaN(t) ? null : Math.floor(t / 1000);
}

/** Unix seconds as `<input type="datetime-local">`'s value, local. */
export function toLocalInput(at) {
  const d = new Date(at * 1000);
  const pad = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** Where a reminder falls: `overdue`, `today`, `upcoming` or `done`. */
export function groupOf(reminder, now = new Date()) {
  if (reminder.done_at) return "done";
  const at = reminder.at * 1000;
  if (at <= now.getTime()) return "overdue";
  const end = new Date(now);
  end.setHours(24, 0, 0, 0);
  return at < end.getTime() ? "today" : "upcoming";
}
