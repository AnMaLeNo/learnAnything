// Le rendu du Markdown du tuteur, écrit ici ; les formules sont affichées par KaTeX.

import katex from "katex";

const echapper = (s: string): string =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

function formule(tex: string, bloc: boolean): string {
  const html = katex.renderToString(tex.trim(), { displayMode: bloc, throwOnError: false });
  return bloc ? `<span class="formule">${html}</span>` : html;
}

function enLigne(brut: string, formules: string[]): string {
  const codes: string[] = [];
  let s = echapper(brut).replace(/`([^`]+)`/g, (_, c: string) => {
    codes.push(c);
    return `\u0000${codes.length - 1}\u0000`;
  });
  s = s
    .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^*\w])\*([^*\s][^*]*?)\*(?!\w)/g, "$1<em>$2</em>");
  return s
    .replace(/\u0000(\d+)\u0000/g, (_, i: string) => `<code>${codes[Number(i)]}</code>`)
    .replace(/\u0001(\d+)\u0001/g, (_, i: string) => formules[Number(i)]);
}

const PUCE = /^\s*[-*•]\s+(.*)$/;
const NUMERO = /^\s*(\d+)[.)]\s+(.*)$/;
const cellules = (ligne: string): string[] =>
  ligne.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());

function blocs(lignes: string[], f: string[]): string {
  const html: string[] = [];
  let i = 0;
  while (i < lignes.length) {
    const ligne = lignes[i];
    if (!ligne.trim()) { i++; continue; }
    if (/^\s*```/.test(ligne)) {
      const code: string[] = [];
      for (i++; i < lignes.length && !/^\s*```/.test(lignes[i]); i++) code.push(lignes[i]);
      i++;
      html.push(`<pre><code>${echapper(code.join("\n"))}</code></pre>`);
      continue;
    }
    const titre = /^(#{1,6})\s+(.*)$/.exec(ligne);
    if (titre) {
      const rang = Math.min(titre[1].length + 1, 4);
      html.push(`<h${rang}>${enLigne(titre[2], f)}</h${rang}>`);
      i++;
      continue;
    }
    if (/^\s*([-*_])\1{2,}\s*$/.test(ligne)) { html.push("<hr>"); i++; continue; }
    if (/^\s*>/.test(ligne)) {
      const cite: string[] = [];
      for (; i < lignes.length && /^\s*>/.test(lignes[i]); i++) cite.push(lignes[i].replace(/^\s*>\s?/, ""));
      html.push(`<blockquote>${blocs(cite, f)}</blockquote>`);
      continue;
    }
    if (/^\s*\|/.test(ligne) && /^\s*\|?[\s:|-]+\|[\s:|-]*$/.test(lignes[i + 1] || "")) {
      const tete = cellules(ligne);
      const rangs: string[][] = [];
      for (i += 2; i < lignes.length && /^\s*\|/.test(lignes[i]); i++) rangs.push(cellules(lignes[i]));
      html.push(
        `<table><thead><tr>${tete.map((c) => `<th>${enLigne(c, f)}</th>`).join("")}</tr></thead><tbody>` +
          rangs.map((r) => `<tr>${r.map((c) => `<td>${enLigne(c, f)}</td>`).join("")}</tr>`).join("") +
          "</tbody></table>",
      );
      continue;
    }
    const liste = PUCE.test(ligne) ? PUCE : NUMERO.test(ligne) ? NUMERO : null;
    if (liste) {
      const debut = liste === NUMERO ? NUMERO.exec(ligne)![1] : null;
      const elements: string[] = [];
      for (; i < lignes.length; i++) {
        const m = liste.exec(lignes[i]);
        if (m) elements.push(m[m.length - 1]);
        else if (lignes[i].trim() && /^\s+/.test(lignes[i])) elements[elements.length - 1] += "\n" + lignes[i].trim();
        else if (!lignes[i].trim() && liste.test(lignes[i + 1] || "")) continue;
        else break;
      }
      const corps = elements.map((e) => `<li>${enLigne(e, f).replace(/\n/g, "<br>")}</li>`).join("");
      html.push(debut ? `<ol start="${debut}">${corps}</ol>` : `<ul>${corps}</ul>`);
      continue;
    }
    const paragraphe: string[] = [];
    for (; i < lignes.length && lignes[i].trim(); i++) {
      const l = lignes[i];
      if (paragraphe.length && (/^\s*(```|#{1,6}\s|>|\|)/.test(l) || PUCE.test(l) || NUMERO.test(l))) break;
      paragraphe.push(l);
    }
    html.push(`<p>${paragraphe.map((l) => enLigne(l, f)).join("<br>")}</p>`);
  }
  return html.join("");
}

/** Le HTML d'un texte en Markdown. */
export function markdown(texte: string): string {
  // Les formules sont mises de côté avant tout le reste, pour que leurs symboles
  // (*, _, |, <) ne soient pas pris pour du Markdown ou du HTML.
  const formules: string[] = [];
  const garder = (tex: string, bloc: boolean): string => {
    formules.push(formule(tex, bloc));
    return `\u0001${formules.length - 1}\u0001`;
  };
  const source = texte
    .replace(/\r/g, "")
    .replace(/\$\$([\s\S]+?)\$\$/g, (_, t: string) => garder(t, true))
    .replace(/\\\[([\s\S]+?)\\\]/g, (_, t: string) => garder(t, true))
    .replace(/\\\(([\s\S]+?)\\\)/g, (_, t: string) => garder(t, false))
    .replace(/\$(?!\s)([^$\n]+?)(?<!\s)\$/g, (_, t: string) => garder(t, false));
  return blocs(source.split("\n"), formules);
}
