import { list, open, copy, action, detail, form, text, textarea, preferences } from "zasbar";

async function github(path, { accept = "application/vnd.github+json", ...options } = {}) {
    const headers = { "Accept": accept, "User-Agent": "zasbar-extension" };
    if (preferences.token) headers.Authorization = `Bearer ${preferences.token}`;
    const res = await fetch(`https://api.github.com${path}`, { ...options, headers });
    if (!res.ok) throw new Error(`GitHub answered ${res.status}`);
    return res;
}

const get = async path => (await github(path)).json();

const links = url => [open(url), copy(url)];

export async function searchRepos(query) {
    if (!query.trim()) return list([{ title: "Type to search repositories" }]);
    const { items } = await get(`/search/repositories?per_page=20&q=${encodeURIComponent(query)}`);
    return list(items.map(r => ({
        title: r.full_name,
        detail: `★ ${r.stargazers_count}`,
        // Enter opens the repository; the README is in the actions menu (Ctrl+K).
        actions: [...links(r.html_url), action("Show README", () => readme(r))],
    })));
}

async function readme(repo) {
    const res = await github(`/repos/${repo.full_name}/readme`, { accept: "application/vnd.github.raw+json" });
    return detail({ title: repo.full_name, markdown: await res.text(), actions: links(repo.html_url) });
}

// The token needs "Issues: read and write" on the repository.
export async function createIssue() {
    if (!preferences.token) throw new Error("Add your token in Settings → Extensions");
    return form({
        title: "Create Issue",
        submitTitle: "Create issue",
        fields: [
            text("repo", "Repository", { required: true, help: "owner/name" }),
            text("title", "Title", { required: true }),
            textarea("body", "Description", { help: "Markdown" }),
        ],
        submit: async ({ repo, title, body }) => {
            if (!/^[\w.-]+\/[\w.-]+$/.test(repo)) throw new Error("Write the repository as owner/name");
            const res = await github(`/repos/${repo}/issues`, { method: "POST", body: JSON.stringify({ title, body }) });
            const issue = await res.json();
            return detail({
                title: "Issue created",
                markdown: `Created **#${issue.number}** in ${repo}.`,
                actions: links(issue.html_url),
            });
        },
    });
}

export async function myPullRequests(query) {
    if (!preferences.token) throw new Error("Add your token in Settings → Extensions");
    const q = encodeURIComponent(`is:pr is:open author:@me ${query}`);
    const { items } = await get(`/search/issues?per_page=30&q=${q}`);
    return list(items.map(pr => ({
        title: pr.title,
        detail: `${pr.repository_url.split("/repos/")[1]} #${pr.number}`,
        actions: links(pr.html_url),
    })));
}
