import { WelcomeScreen } from "@/components/WelcomeScreen";
import { useAppInfo } from "@/hooks/useAppInfo";
import { ShellLayout } from "@/layouts/ShellLayout";

export function App() {
  const { appInfo, isLoading, error, refresh } = useAppInfo();

  return (
    <ShellLayout footerText="SUTRA · Milestone 1 Foundation">
      <WelcomeScreen
        appInfo={appInfo}
        isLoading={isLoading}
        error={error}
        onRetry={refresh}
      />
    </ShellLayout>
  );
}
