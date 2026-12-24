/** Les couleurs du haut de la page, de jour et de nuit : celles d'`index.css`, qu'une balise ne sait pas lire. */
const COLORS = {
  ground: ["#f5f2ea", "#111513"],
  paper: ["#fffdf9", "#171c19"],
} as const;

/** La barre du navigateur, sur un téléphone, prolonge la page : le papier de la leçon, ou le fond des autres lieux. */
export function BarColor({ of }: { of: keyof typeof COLORS }) {
  const [light, dark] = COLORS[of];
  return (
    <>
      <meta name="theme-color" content={light} media="(prefers-color-scheme: light)" />
      <meta name="theme-color" content={dark} media="(prefers-color-scheme: dark)" />
    </>
  );
}
