const scenes = {
  workspace: ["项目、文件、变量。", "在同一个工作区里选项目、改变量，从菜单栏或托盘一键同步。", "Envo 工作区与托盘快捷面板"],
  "repo-sync": ["换台电脑，接着开发。", "SSH 与 HTTPS 地址都能匹配到同一个 Git 仓库，还原已同步的配置文件。", "在另一台电脑克隆同一个仓库并同步配置"],
  "device-override": ["给这台设备留一个例外。", "把 API_ENDPOINT 覆写为本机地址，其他设备继续使用共享值。", "在编辑器里为本机覆写 API_ENDPOINT"],
  conflict: ["同一个键改了两次，由你选。", "对照基线、本地与远端值，逐键决定保留哪次修改。", "LOG_LEVEL 的共同基线、本地修改与远端修改"],
};
const stills = { "repo-sync": "repo-sync-still.png", "device-override": "device-override-still.png" };
const tabs = document.querySelectorAll("[data-scene]");
for (const button of tabs) {
  button.addEventListener("click", () => {
    const key = button.dataset.scene;
    const [title, caption, alt] = scenes[key];
    const path = "./media/" + key + ".webp";
    for (const tab of tabs) tab.setAttribute("aria-pressed", String(tab === button));
    document.querySelector("#stage").classList.toggle("detail", key !== "workspace");
    document.querySelector("#still").srcset = stills[key] ? "./media/" + stills[key] : path;
    document.querySelector("#preview").src = path;
    document.querySelector("#preview").alt = alt;
    document.querySelector("#full-size").href = path;
    document.querySelector("#caption-title").textContent = title;
    document.querySelector("#caption-text").textContent = caption;
  });
}

const repo = "kurtloong/envo";
const links = [...document.querySelectorAll("[data-platform]")];
const note = document.querySelector("#availability");
async function github(path) {
  const response = await fetch("https://api.github.com/repos/" + repo + path, {
    signal: AbortSignal.timeout(6000),
  });
  if (response.status === 404) return null;
  if (!response.ok) throw new Error("GitHub unavailable");
  return response.json();
}

async function resolveDownloads() {
  const release = await github("/releases/latest");
  if (release) {
    const assets = links.map(link => release.assets.find(asset => {
      const platform = link.dataset.platform;
      return asset.name.endsWith("-" + platform + (platform === "windows-x64" ? ".exe" : ".dmg"));
    }));
    if (assets.every(Boolean)) {
      links.forEach((link, i) => { link.href = assets[i].browser_download_url; });
      note.textContent = "当前正式版本 " + release.tag_name + "。选择与你的设备匹配的安装包。";
      return;
    }
    links.forEach(link => { link.href = release.html_url; });
    note.textContent = "当前正式版本 " + release.tag_name + "。在 GitHub 发布页选择对应架构。";
    return;
  }
  note.textContent = "目前提供测试构建。登录 GitHub 后可下载对应平台的压缩包。";
  // Prefer builds of reviewed main commits. The initial public preview came from a maintainer's release rehearsal.
  const runs = await github("/actions/workflows/ci.yml/runs?branch=main&event=push&status=success&per_page=1");
  const candidates = [runs?.workflow_runs?.[0]?.id, 46382452037].filter(Boolean);
  for (const run of candidates) {
    const result = await github("/actions/runs/" + run + "/artifacts");
    const artifacts = links.map(link => result?.artifacts?.find(a => !a.expired && a.name === "installer-" + link.dataset.platform));
    if (!artifacts.every(Boolean)) continue;
    links.forEach((link, i) => {
      link.href = "https://github.com/" + repo + "/actions/runs/" + run + "/artifacts/" + artifacts[i].id;
      link.querySelector(".format").textContent = link.dataset.platform === "windows-x64" ? "EXE / MSI" : "DMG";
    });
    return;
  }
  note.textContent = "当前没有可下载的正式版或有效测试包。可从 GitHub 查看构建记录与源码。";
}
resolveDownloads().catch(() => {
  note.textContent = "到 GitHub 查看可用安装包。测试构建下载需要登录。";
});
