import { useTranslation } from "react-i18next";
import { GameFolderSetup } from "../../components/GameFolderSetup";
import { needsSetup, useSettings } from "../../lib/settings";
import { CspCard } from "./CspCard";
import { InstallPanel } from "./InstallPanel";
import { InstalledList } from "./InstalledList";

export function ModsPage() {
  const { t } = useTranslation();
  const { data: settings } = useSettings();
  if (!settings) return null;
  if (needsSetup(settings)) return <GameFolderSetup />;
  return (
    <div className="mx-auto flex max-w-4xl flex-col gap-4">
      <h1 className="text-2xl font-semibold">{t("nav.mods")}</h1>
      <InstallPanel />
      <InstalledList />
      <CspCard />
    </div>
  );
}
