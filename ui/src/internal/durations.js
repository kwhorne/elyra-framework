// How long, as people say it (RFC 0110): *5 minutes*, *3 hours*, *4
// days*, *2 weeks*, *3 months*: the largest unit that reads well, rounded
// down, never less than a minute. `words` is a component's `stage` words.

const MINUTE = 60;
const HOUR = 3600;
const DAY = 86_400;

/** `seconds` as one unit, in `words`' language. */
export function span(seconds, words) {
  const s = Math.max(0, Number(seconds) || 0);
  if (s < HOUR) return words.minutes(Math.max(1, Math.floor(s / MINUTE)));
  if (s < DAY) return words.hours(Math.floor(s / HOUR));
  if (s < 14 * DAY) return words.days(Math.floor(s / DAY));
  if (s < 60 * DAY) return words.weeks(Math.floor(s / (7 * DAY)));
  return words.months(Math.floor(s / (30 * DAY)));
}

/** How long since `at` (Unix seconds), by `now` (the server's, else this clock). */
export function since(at, now = undefined) {
  return Math.max(0, (now ?? Math.floor(Date.now() / 1000)) - at);
}
