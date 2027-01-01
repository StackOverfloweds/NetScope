import { NavLink, Outlet, useLocation } from "react-router";
import { ThemeToggle } from "@/features/settings/ThemeToggle";
import { navigation } from "@/navigation";
import { cn } from "@/utils/cn";
import { Notifications } from "./Notifications";

export function AppLayout() {
  const { pathname } = useLocation();
  const title = navigation.find((item) => item.path === pathname)?.title ?? "NetScope";

  return (
    <div className="flex h-screen">
      <aside className="bg-card flex w-64 shrink-0 flex-col border-r">
        <p className="flex h-14 items-center px-5 text-base font-semibold">NetScope</p>
        <nav aria-label="Main" className="flex-1 overflow-y-auto px-3 py-2">
          <ul className="space-y-1">
            {navigation.map(({ path, title: label, icon: Icon }) => (
              <li key={path}>
                <NavLink
                  to={path}
                  end
                  className={({ isActive }) =>
                    cn(
                      "flex items-center gap-3 rounded-md px-3 py-2 transition-colors",
                      isActive
                        ? "bg-accent text-accent-foreground font-medium"
                        : "text-muted-foreground hover:bg-muted hover:text-foreground",
                    )
                  }
                >
                  <Icon className="size-4 shrink-0" aria-hidden />
                  {label}
                </NavLink>
              </li>
            ))}
          </ul>
        </nav>
      </aside>
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="bg-card flex h-14 shrink-0 items-center justify-between border-b px-6">
          <h1 className="text-base font-semibold">{title}</h1>
          <ThemeToggle />
        </header>
        <main className="flex-1 overflow-y-auto p-6">
          <Outlet />
        </main>
      </div>
      <Notifications />
    </div>
  );
}
