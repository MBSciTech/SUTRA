import { useCallback, useEffect, useState } from "react";
import { fetchAppInfo } from "@/services/appService";
import type { AppInfo } from "@/types/app";

export interface UseAppInfoState {
  appInfo: AppInfo | null;
  isLoading: boolean;
  error: string | null;
  refresh: () => void;
}

export function useAppInfo(): UseAppInfoState {
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [isLoading, setIsLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);
  const [requestTick, setRequestTick] = useState<number>(0);

  const refresh = useCallback(() => {
    setRequestTick((tick) => tick + 1);
  }, []);

  useEffect(() => {
    let active = true;
    setIsLoading(true);
    setError(null);

    fetchAppInfo()
      .then((info) => {
        if (!active) return;
        setAppInfo(info);
      })
      .catch((err: unknown) => {
        if (!active) return;
        const message =
          err instanceof Error
            ? err.message
            : "Unable to communicate with the SUTRA backend.";
        setError(message);
      })
      .finally(() => {
        if (active) {
          setIsLoading(false);
        }
      });

    return () => {
      active = false;
    };
  }, [requestTick]);

  return { appInfo, isLoading, error, refresh };
}
