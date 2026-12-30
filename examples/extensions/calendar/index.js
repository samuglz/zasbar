import { list, open, oauth, language, t } from "zasbar";

const API = "https://www.googleapis.com/calendar/v3/calendars/primary/events";

export async function events(query) {
  const params = `maxResults=20&singleEvents=true&orderBy=startTime&timeMin=${new Date().toISOString()}` +
    (query.trim() ? `&q=${encodeURIComponent(query.trim())}` : "");
  const reply = await fetch(`${API}?${params}`, { headers: { Authorization: `Bearer ${oauth.token}` } });
  if (!reply.ok) return list([{ title: t("Google answered {status}", { status: reply.status }) }]);

  const { items = [] } = await reply.json();
  if (!items.length) return list([{ title: t("No upcoming events") }]);

  return list(items.map(event => ({
    title: event.summary || t("(no title)"),
    detail: when(event.start),
    actions: [
      ...(event.hangoutLink ? [open(event.hangoutLink)] : []),
      ...(event.htmlLink ? [open(event.htmlLink)] : []),
    ],
  })));
}

// All-day events only have a date.
function when({ dateTime, date }) {
  if (!dateTime) return date;
  return new Date(dateTime).toLocaleString(language);
}
