import { list, open, copy, preferences } from "zasbar";

async function github(path) {
    const headers = { "Accept": "application/vnd.github+json", "User-Agent": "zasbar-extension" };
    if (preferences.token) headers.Authorization = `Bearer ${preferences.token}`;
    const res = await fetch(`https://api.github.com${path}`, { headers });
    if (!res.ok) throw new Error(`GitHub answered ${res.status}`);
    return res.json();
}

const links = url => [open(url), copy(url)];

export async function searchRepos(query) {
    if (!query.trim()) return list([{ title: "Type to search repositories" }]);
    const { items } = await github(`/search/repositories?per_page=20&q=${encodeURIComponent(query)}`);
    return list(items.map(r => ({ title: r.full_name, detail: `★ ${r.stargazers_count}`, actions: links(r.html_url) })));
}

export async function myPullRequests(query) {
    if (!preferences.token) throw new Error("Add your token in Settings → Extensions");
    const q = encodeURIComponent(`is:pr is:open author:@me ${query}`);
    const { items } = await github(`/search/issues?per_page=30&q=${q}`);
    return list(items.map(pr => ({
        title: pr.title,
        detail: `${pr.repository_url.split("/repos/")[1]} #${pr.number}`,
        actions: links(pr.html_url),
    })));
}
