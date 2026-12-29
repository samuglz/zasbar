# Writing Zasbar extensions

An extension adds commands to Zasbar. It is a folder with two files, written in JavaScript.
A complete example is in [examples/extensions/github](../examples/extensions/github).

## Install

Copy the folder to `%LOCALAPPDATA%\zasbar\extensions\<id>`. The id is the folder name: lowercase
letters, digits and hyphens. Then turn it on in **Settings → Extensions**. Nothing runs until
you do, and Zasbar shows the domains it will be able to reach.

## `zasbar.json`

```json
{
  "api": 1,
  "title": "GitHub",
  "description": "Search repositories",
  "version": "1.0.0",
  "author": "you",
  "commands": [{ "name": "searchRepos", "title": "Search Repositories" }],
  "network": ["api.github.com"],
  "preferences": [{ "name": "token", "title": "Token", "type": "password" }]
}
```

- `api` is the API version. This is version 1.
- `commands`: 1 to 20. `name` is the function to call: letters, digits and `_`.
- `network`: exact domain names. No wildcards, ports, IP addresses or `localhost`.
  Changing this list turns the extension off until the user approves it again.
- `preferences`: optional settings the user fills in. `"type": "password"` hides the value and
  stores it encrypted for the Windows user.

## `index.js`

One file, an ES module. Each command is an exported function that receives what the user typed
and returns a list. It is called when the command opens (with `""`) and after the user stops
typing.

```js
import { list, open, copy, preferences } from "zasbar";

export async function searchRepos(query) {
  const res = await fetch(`https://api.github.com/search/repositories?q=${encodeURIComponent(query)}`);
  const { items } = await res.json();
  return list(items.map(r => ({
    title: r.full_name,
    detail: `★ ${r.stargazers_count}`,
    actions: [open(r.html_url), copy(r.html_url)],
  })));
}
```

## API

| Name | What it does |
|------|--------------|
| `list(items)` | Each item has a `title`, an optional `detail` and optional `actions` |
| `open(url)` | Action: open an `http` or `https` page in the browser |
| `copy(text)` | Action: copy text |
| `preferences` | The values the user typed, by name. Missing ones are `undefined` |
| `fetch(url, { method, headers, body })` | Returns `status`, `ok`, `text()` and `json()` |

Actions are data: Zasbar runs them only when the user picks them. Enter runs the first one.
Each item can have one `open` and one `copy`.

`fetch` only reaches HTTPS on the domains in `network`, including every redirect. It does not
keep cookies. You cannot set the `Host`, `Cookie` or `Content-Length` headers.

## This is not Node

There is no `require`, `process`, file system, timers or way to run programs. npm packages work
only if they are plain JavaScript, need nothing from Node or the browser, and you bundle them
into `index.js`. TypeScript must be compiled before publishing.

## Limits

32 MB of memory, 20 seconds per call, 15 seconds and 5 MB per request, 5 redirects, 50 results,
2 MB for `index.js`. Requests run one after another.

## Debugging

An exception appears as a row with its message, so `throw new Error("...")` is a way to tell the
user what is missing. The command restarts each time it is opened.
