export const card = "flex flex-col gap-3 rounded-xl border border-line bg-panel p-4";
const control = "rounded-md border border-line bg-bg px-2 py-1.5 text-sm text-text outline-none focus:border-accent";

export function Slider(props: {
  id: string;
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  display: string;
  onChange: (v: number) => void;
}) {
  return (
    <div className="flex flex-col gap-1">
      <div className="flex justify-between text-sm">
        <label htmlFor={props.id}>{props.label}</label>
        <span className="text-muted">{props.display}</span>
      </div>
      <input
        id={props.id}
        type="range"
        min={props.min}
        max={props.max}
        step={props.step ?? 1}
        value={props.value}
        onChange={(e) => props.onChange(Number(e.target.value))}
        className="accent-accent"
      />
    </div>
  );
}

export function NumberField(props: { id: string; label: string; value: number; min: number; max: number; onChange: (v: number) => void }) {
  return (
    <label htmlFor={props.id} className="flex items-center justify-between gap-3 text-sm">
      {props.label}
      <input
        id={props.id}
        type="number"
        min={props.min}
        max={props.max}
        value={props.value}
        onChange={(e) => {
          const v = Number(e.target.value);
          if (e.target.value !== "" && Number.isFinite(v)) props.onChange(Math.min(props.max, Math.max(props.min, Math.round(v))));
        }}
        className={`${control} w-24 text-right`}
      />
    </label>
  );
}

export function SelectField(props: {
  id: string;
  label: string;
  value: string;
  options: { value: string; label: string }[];
  onChange: (v: string) => void;
}) {
  return (
    <label htmlFor={props.id} className="flex items-center justify-between gap-3 text-sm">
      {props.label}
      <select id={props.id} value={props.value} onChange={(e) => props.onChange(e.target.value)} className={control}>
        {props.options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
    </label>
  );
}

export function Toggle(props: { id: string; label: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <label htmlFor={props.id} className="flex items-center justify-between gap-3 text-sm">
      {props.label}
      <input id={props.id} type="checkbox" checked={props.checked} onChange={(e) => props.onChange(e.target.checked)} className="accent-accent" />
    </label>
  );
}

export function ChoiceGroup<T extends string>(props: {
  name: string;
  legend: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
}) {
  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="mb-1 text-sm">{props.legend}</legend>
      <div className="flex flex-wrap gap-2">
        {props.options.map((o) => (
          <label
            key={o.value}
            className={`cursor-pointer rounded-md border px-3 py-1.5 text-sm has-[:focus-visible]:outline has-[:focus-visible]:outline-accent ${
              props.value === o.value ? "border-accent bg-accent text-accent-text" : "border-line hover:border-accent"
            }`}
          >
            <input
              type="radio"
              name={props.name}
              value={o.value}
              checked={props.value === o.value}
              onChange={() => props.onChange(o.value)}
              className="sr-only"
            />
            {o.label}
          </label>
        ))}
      </div>
    </fieldset>
  );
}
