import { Link } from "@tanstack/react-router";
import { Car, Globe, Library, Package, Settings, type LucideIcon } from "lucide-react";
import { useTranslation } from "react-i18next";

type NavItem = { to: "/drive" | "/library" | "/online" | "/mods" | "/settings"; label: string; icon: LucideIcon };

const MAIN: NavItem[] = [
  { to: "/drive", label: "nav.drive", icon: Car },
  { to: "/library", label: "nav.library", icon: Library },
  { to: "/online", label: "nav.online", icon: Globe },
  { to: "/mods", label: "nav.mods", icon: Package },
];
const FOOTER: NavItem = { to: "/settings", label: "nav.settings", icon: Settings };

function NavLink({ item }: { item: NavItem }) {
  const { t } = useTranslation();
  const Icon = item.icon;
  return (
    <Link
      to={item.to}
      className="flex items-center gap-3 rounded-md px-3 py-2 text-sm text-muted hover:bg-line hover:text-text"
      activeProps={{ className: "bg-line !text-text font-medium", "aria-current": "page" }}
    >
      <Icon size={18} aria-hidden />
      {t(item.label)}
    </Link>
  );
}

export function Sidebar() {
  return (
    <nav className="flex w-52 shrink-0 flex-col gap-1 border-r border-line bg-panel p-2">
      {MAIN.map((item) => (
        <NavLink key={item.to} item={item} />
      ))}
      <div className="flex-1" />
      <NavLink item={FOOTER} />
    </nav>
  );
}
