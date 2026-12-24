import { LoaderCircle, type LucideIcon } from "lucide-react";
import type { ButtonHTMLAttributes, ReactNode, Ref } from "react";
import { Link, type LinkProps } from "react-router";
import { cx } from "../lib/classes";

type Style = {
  /** `primary` : le geste qu'on attend de la personne, un seul par endroit. */
  look?: "primary" | "plain" | "quiet" | "danger";
  small?: boolean;
  icon?: LucideIcon;
  children: ReactNode;
};

const LOOKS = {
  primary: "bg-green text-on-green hover:bg-green/88 active:bg-green/80",
  plain: "border border-line bg-paper text-ink hover:border-edge hover:bg-sunk/60 active:bg-sunk",
  quiet: "text-soft hover:bg-sunk hover:text-ink active:bg-line/70",
  danger: "border border-line bg-paper text-bad hover:border-bad/45 hover:bg-bad-tint active:bg-bad/15",
};

const dress = ({ look = "plain", small }: Style, className?: string) =>
  cx(
    "tap relative inline-flex shrink-0 items-center justify-center gap-2 font-medium whitespace-nowrap transition-colors duration-150 select-none disabled:opacity-50 aria-busy:opacity-100",
    small ? "h-9 rounded-[0.7rem] px-3.25 text-small" : "h-11 rounded-[0.8rem] px-5 text-body",
    LOOKS[look],
    className,
  );

type ButtonProps = Style & { busy?: boolean; ref?: Ref<HTMLButtonElement> } & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children">;

/** `busy` : le geste est en route. */
export function Button({ look, small, icon: Icon, busy, children, className, type = "button", disabled, ...rest }: ButtonProps) {
  return (
    // oxlint-disable-next-line react/button-has-type
    <button type={type} disabled={disabled || busy} aria-busy={busy || undefined} className={dress({ look, small, children }, className)} {...rest}>
      <span className={cx("inline-flex items-center gap-2 transition-opacity", busy && "opacity-0")}>
        {Icon && <Icon size={small ? 16 : 18} className="-ml-0.5" aria-hidden />}
        {children}
      </span>
      {busy && <LoaderCircle size={18} className="absolute animate-spin" aria-hidden />}
    </button>
  );
}

/** Un lien de l'appli qui a l'allure d'un bouton. */
export function ButtonLink({ look, small, icon: Icon, children, className, ...rest }: Style & Omit<LinkProps, "children">) {
  return (
    <Link className={dress({ look, small, children }, className as string | undefined)} {...rest}>
      {Icon && <Icon size={small ? 16 : 18} className="-ml-0.5" aria-hidden />}
      {children}
    </Link>
  );
}

const ICON =
  "tap inline-grid size-9 shrink-0 place-items-center rounded-[0.7rem] text-soft transition-colors duration-150 hover:bg-sunk hover:text-ink active:bg-line/70 disabled:opacity-50";

type Icon = { label: string; icon: LucideIcon; size?: number };

/** Un bouton sans mot : son nom se lit au survol, et par un lecteur d'écran. */
export const IconButton = ({ label, icon: Icon, size = 20, className, ...rest }: Icon & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children">) => (
  <button type="button" aria-label={label} title={label} className={cx(ICON, className)} {...rest}>
    <Icon size={size} aria-hidden />
  </button>
);

export const IconLink = ({ label, icon: Icon, size = 20, className, ...rest }: Icon & Omit<LinkProps, "children" | "className"> & { className?: string }) => (
  <Link aria-label={label} title={label} className={cx(ICON, className)} {...rest}>
    <Icon size={size} aria-hidden />
  </Link>
);
