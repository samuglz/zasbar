// El módulo "zasbar" que importa una extensión. Todo lo que puede hacer está aquí.
const send = globalThis.__send;
delete globalThis.__send;
export const preferences = Object.freeze(globalThis.__preferences);
delete globalThis.__preferences;

export const list = items => ({ type: "list", items });
export const open = url => ({ type: "open", url: String(url) });
export const copy = text => ({ type: "copy", text: String(text) });
export const action = (title, run, options = {}) =>
    ({ type: "run", title: String(title), run, confirm: options.confirm, danger: Boolean(options.danger) });

// Las funciones de las acciones de la última lista: fuera del proceso solo viaja su número.
let handlers = [];

globalThis.fetch = async (url, options = {}) => {
    const headers = Object.entries(options.headers || {}).map(([name, value]) => [name, String(value)]);
    const [status, body] = send(String(options.method || "GET").toUpperCase(), String(url), headers,
        options.body === undefined ? "" : String(options.body));
    return {
        status: Number(status),
        ok: Number(status) >= 200 && Number(status) < 300,
        text: async () => body,
        json: async () => JSON.parse(body),
    };
};

export async function run(extension, command, query) {
    if (typeof extension[command] !== "function") throw new Error("Missing command: " + command);
    const result = await extension[command](query);
    handlers = [];
    return JSON.stringify(result, (key, value) =>
        value && value.type === "run" && typeof value.run === "function"
            ? { ...value, id: handlers.push(value.run) - 1, run: undefined }
            : value);
}

export async function act(id) {
    if (!handlers[id]) throw new Error("That action is no longer available");
    await handlers[id]();
    return "";
}
