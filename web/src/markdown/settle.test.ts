import { describe, expect, it } from "vitest";
import { COMING, settle } from "./settle";

describe("ce qui n'est pas fini", () => {
  it.each([
    // Une formule attend.
    ["On a $x + 1", "On a"],
    ["On a $", "On a"],
    ["On a $x$ et $y", "On a $x$ et"],
    ["Donc $$a = b", "Donc"],
    ["Donc :\n\n$$\na = b", "Donc :"],
    ["Donc \\(a + b", "Donc"],
    ["Donc \\", "Donc"],
    ["Donc :\n\n```math\na", "Donc :"],
    // Un prix n'est pas une formule.
    ["Il a 10 $ et 20 $ en", "Il a 10 $ et 20 $ en"],
    ["Il coûte $20 ou $30 en", "Il coûte $20 ou $30 en"],
    // Le gras, l'italique et le code se ferment.
    ["Un **mot impor", "Un **mot impor**"],
    ["Un **mot ", "Un **mot**"],
    ["Un **mot*", "Un **mot**"],
    ["Un **", "Un"],
    ["Un **mot *très* impor", "Un **mot *très* impor**"],
    ["Un *mot", "Un *mot*"],
    ["Un **mot** et `du co", "Un **mot** et `du co`"],
    ["Le **prix de $x", "Le **prix de**"],
    // Ce qui n'ouvre rien reste.
    ["Alors x_1 et ~5", "Alors x_1 et ~5"],
    ["Alors 3 * 4 = 12", "Alors 3 * 4 = 12"],
    ["- **a** : un\n- **b", "- **a** : un\n- **b**"],
    // Un lien n'est encore que ses mots.
    ["Lis [cette pa", "Lis cette pa"],
    ["Lis [cette page]", "Lis cette page"],
    ["Lis [cette page](https://exe", "Lis cette page"],
    ["Lis [cette page](https://exemple.fr) et", "Lis [cette page](https://exemple.fr) et"],
    ["Entre [0, 1] et", "Entre [0, 1] et"],
    // Un bloc qui s'annonce ne se montre pas.
    ["Fini.\n\n##", "Fini."],
    ["Fini.\n\n## Titre", "Fini.\n\n## Titre"],
    ["Voici :\n-", "Voici :"],
    ["Voici :\n1.", "Voici :"],
    ["Fini.\n\n> [!ques", "Fini."],
    ["Fini.\n\n> [!question]\n> ", "Fini."],
    ["Fini.\n\n> [!question]\n> Combien font **3", "Fini.\n\n> [!question]\n> Combien font **3**"],
    ["Fini.\n\n``", "Fini."],
    ["Juste.\n\n> [!app", "Juste."],
    ["Juste.\n\n> [!appris] Sous", "Juste."],
    ["Juste.\n\n> [!appris] Soustraction\n", "Juste.\n\n> [!appris] Soustraction"],
    ["Juste.\n\n> [!appris] Soustraction\n\n## Div", "Juste.\n\n> [!appris] Soustraction\n\n## Div"],
    // Un tableau attend sa deuxième ligne.
    ["Fini.\n\n| a | b |", "Fini."],
    ["Fini.\n\n| a | b |\n|--", "Fini."],
    ["Fini.\n\n| a | b |\n|---|---|\n| 1 |", "Fini.\n\n| a | b |\n|---|---|\n| 1 |"],
  ])("%j", (text, shown) => {
    expect(settle(text)).toBe(shown);
  });

  it("laisse tranquille un texte fini, dessin et formule compris", () => {
    const whole = "## Titre\n\nUn **mot**, $x$.\n\n```svg\n<svg/>\n```\n\n$$\na\n$$\n\n| a |\n|---|\n| b |\n\n> [!question]\n> Combien ?";
    expect(settle(whole)).toBe(whole);
    expect(settle("$$\na\n$$")).toBe("$$\na\n$$");
    expect(settle("```svg\n<svg/>\n```")).toBe("```svg\n<svg/>\n```");
  });

  it("annonce un dessin, et ne montre du code que ce qui est écrit", () => {
    expect(settle("Regarde :\n\n```svg\n<svg viewBox=")).toBe("Regarde :");
    expect(settle('Regarde :\n\n```svg\n<svg viewBox="0 0 340 190"><title>Tr')).toBe(`Regarde :\n\n\`\`\`${COMING}\n0 0 340 190\n\`\`\``);
    expect(settle("> ```svg\n> <svg viewBox='0 0 9 9'")).toBe(`> \`\`\`${COMING}\n> 0 0 9 9\n> \`\`\``);
    expect(settle("```js\nlet a = $x\n``")).toBe("```js\nlet a = $x");
  });

  it("ne cache pas la fin d'un paragraphe derrière un prix", () => {
    const price = `Un livre coûte $20 ${"et on le garde longtemps ".repeat(8)}`;
    expect(settle(price)).toBe(price.trimEnd());
  });

  it("ne montre jamais une marque nue, où que le texte s'arrête", () => {
    const whole = "C'est **juste** : $f(x) = 5x$ gagne.\n\n## Le `code`\n\n> [!question]\n> Que vaut **$a$** ?";
    for (let end = 1; end <= whole.length; end += 1) {
      const shown = settle(whole.slice(0, end));
      // Une fois retirées les marques qui vont par deux, il n'en reste aucune.
      const bare = shown.replace(/\$[^$]+\$|`[^`]+`/g, "x").replace(/\*\*[^*]+\*\*/g, "x");
      expect(bare, `« ${shown} »`).not.toMatch(/[$`*]/);
      expect(shown).not.toMatch(/\[!(?!question\]\n> .)/);
    }
  });
});
