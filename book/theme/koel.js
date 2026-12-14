// Put the koel wordmark in the menu bar, linking back to the landing page one level up.
(() => {
  const title = document.querySelector(".menu-title");
  if (!title) return;
  const home = (typeof path_to_root === "string" ? path_to_root : "") + "../";
  title.innerHTML =
    `<a class="koel-home" href="${home}" aria-label="koel home">` +
    `<img class="on-light" src="${home}logo-ink.svg" alt="" width="111" height="32">` +
    `<img class="on-dark" src="${home}logo.svg" alt="" width="111" height="32"></a>` +
    `<span class="koel-sep" aria-hidden="true"></span><span>Book</span>`;
})();

// mdbook's bundled highlight.js has no Verilog grammar: register a small one and colour those blocks.
(() => {
  if (typeof hljs === "undefined") return;
  hljs.registerLanguage("verilog", (h) => ({
    keywords: {
      keyword: "module endmodule input output inout wire reg logic assign always always_ff always_comb " +
        "posedge negedge begin end if else case casez endcase default for generate endgenerate " +
        "localparam parameter integer initial function endfunction signed",
      built_in: "$signed $unsigned $clog2 $display $finish",
    },
    contains: [
      h.C_LINE_COMMENT_MODE,
      h.C_BLOCK_COMMENT_MODE,
      h.QUOTE_STRING_MODE,
      { className: "number", begin: /\b\d*'s?[bodhBODH][0-9a-fA-FxzXZ_]+|\b\d+\b/ },
      { className: "meta", begin: /`\w+/ },
    ],
  }));
  document.querySelectorAll("code.language-verilog").forEach((el) => hljs.highlightBlock(el));
})();
