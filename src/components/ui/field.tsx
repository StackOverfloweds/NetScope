import { useId, type ComponentProps, type ReactNode } from "react";
import { cn } from "@/utils/cn";

const control =
  "bg-background h-9 w-full rounded-md border px-3 focus-visible:outline-2 disabled:opacity-50 aria-invalid:border-destructive";

interface FieldProps {
  label: string;
  hint?: ReactNode;
  error?: string | undefined;
}

function useField({ label, hint, error }: FieldProps, render: (props: { id: string; "aria-describedby": string | undefined; "aria-invalid": boolean }) => ReactNode) {
  const id = useId();
  const note = error ?? hint;
  return (
    <div>
      <label htmlFor={id} className="mb-1.5 block font-medium">
        {label}
      </label>
      {render({ id, "aria-describedby": note ? `${id}-note` : undefined, "aria-invalid": error !== undefined })}
      {note && (
        <p id={`${id}-note`} className={cn("mt-1", error ? "text-destructive" : "text-muted-foreground")}>
          {note}
        </p>
      )}
    </div>
  );
}

export function InputField({ label, hint, error, className, ...props }: FieldProps & ComponentProps<"input">) {
  return useField({ label, hint, error }, (ids) => <input className={cn(control, className)} {...ids} {...props} />);
}

export function SelectField({ label, hint, error, className, ...props }: FieldProps & ComponentProps<"select">) {
  return useField({ label, hint, error }, (ids) => <select className={cn(control, className)} {...ids} {...props} />);
}
