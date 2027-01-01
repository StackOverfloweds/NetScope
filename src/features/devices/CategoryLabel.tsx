import type { DeviceCategory } from "@/types/models";
import { categories } from "./categories";

export function CategoryLabel({ category }: { category: DeviceCategory }) {
  const { label, icon: Icon } = categories[category];
  return (
    <span className="flex items-center gap-2 whitespace-nowrap">
      <Icon className="size-4 shrink-0" aria-hidden /> {label}
    </span>
  );
}
