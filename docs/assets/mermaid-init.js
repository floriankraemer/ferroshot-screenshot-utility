// mdBook emits fenced mermaid blocks as <pre><code class="language-mermaid">; mermaid wants <pre class="mermaid">.
document.querySelectorAll("pre > code.language-mermaid").forEach((code) => {
  const pre = code.parentElement;
  pre.className = "mermaid";
  pre.textContent = code.textContent;
});
mermaid.initialize({ startOnLoad: false, theme: "default" });
mermaid.run({ querySelector: "pre.mermaid" });
