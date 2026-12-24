import { ChevronDown } from "lucide-react";
import { createContext, type InputHTMLAttributes, type ReactNode, type SelectHTMLAttributes, type TextareaHTMLAttributes, useContext, useId, useMemo } from "react";
import { cx } from "../lib/classes";

const BOX =
  "w-full min-w-0 rounded-[0.8rem] border border-edge bg-paper px-3.5 text-body text-ink transition-colors hover:border-soft focus:border-green focus:outline-2 focus:outline-offset-0 focus:outline-green/30 pointer-coarse:text-[1rem]";

/** Le champ sous une question : son identifiant, et celui de la note qui le décrit. */
const FieldContext = createContext<{ id?: string; "aria-describedby"?: string }>({});

type FieldProps = {
  label: ReactNode;
  hint?: ReactNode;
  /** Une grande question, posée comme un titre. */
  isQuestion?: boolean;
  isOptional?: boolean;
  className?: string;
  children: ReactNode;
};

export function Field({ label, hint, isQuestion, isOptional, className, children }: FieldProps) {
  const id = useId();
  const note = `${id}-note`;
  const context = useMemo(() => ({ id, "aria-describedby": hint ? note : undefined }), [id, note, hint]);
  return (
    <div className={cx("grid min-w-0 content-start gap-2", className)}>
      <div>
        <div className="flex flex-wrap items-baseline gap-x-2.5">
          <label htmlFor={id} className={isQuestion ? "font-book text-[1.1875rem] leading-snug font-strong tracking-tight" : "text-small font-medium"}>
            {label}
          </label>
          {isOptional && <span className="text-tiny text-soft">facultatif</span>}
        </div>
        {hint && (
          <p id={note} className="mt-0.5 text-small text-soft">
            {hint}
          </p>
        )}
      </div>
      <FieldContext value={context}>{children}</FieldContext>
    </div>
  );
}

type Typed<Attributes> = Omit<Attributes, "onChange" | "value"> & { value: string; onChange: (value: string) => void };

/** `unit` : ce que compte le nombre, écrit au bout du champ. */
export const Input = ({ value, onChange, unit, className, ...rest }: Typed<InputHTMLAttributes<HTMLInputElement>> & { unit?: string }) => (
  <span className="relative grid">
    <input {...useContext(FieldContext)} value={value} onChange={(event) => onChange(event.target.value)} autoComplete="off" className={cx(BOX, "h-11", unit && "pr-12", className)} {...rest} />
    {unit && (
      <span aria-hidden className="pointer-events-none absolute inset-y-0 right-3.5 flex items-center text-small text-soft">
        {unit}
      </span>
    )}
  </span>
);

/** Il grandit avec ce qu'on y écrit : une copie invisible du texte, dans la même case, lui donne sa hauteur. */
export function TextArea({ value, onChange, className, ...rest }: Typed<TextareaHTMLAttributes<HTMLTextAreaElement>>) {
  const text = "col-start-1 row-start-1 py-2.5 leading-normal whitespace-pre-wrap wrap-anywhere";
  return (
    <div className="grid">
      <textarea
        {...useContext(FieldContext)}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        dir="auto"
        className={cx(BOX, text, "resize-none quiet-scroll", className)}
        {...rest}
      />
      <div aria-hidden className={cx(BOX, text, "invisible max-h-[60dvh] overflow-hidden", className)}>
        {value}{" "}
      </div>
    </div>
  );
}

export const Select = ({ value, onChange, className, children, ...rest }: Typed<SelectHTMLAttributes<HTMLSelectElement>>) => (
  <span className={cx("relative grid", className)}>
    <select {...useContext(FieldContext)} value={value} onChange={(event) => onChange(event.target.value)} className={cx(BOX, "h-11 appearance-none truncate pr-10")} {...rest}>
      {children}
    </select>
    <ChevronDown size={18} className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 text-soft" aria-hidden />
  </span>
);
