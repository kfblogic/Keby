import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { WEATHER_EVENT, weatherApi, type WeatherView } from "./ipc";

export function useWeather() {
  const [view, setView] = useState<WeatherView | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    weatherApi.get().then(setView, (e) => setError(String(e)));
    const un = listen<WeatherView>(WEATHER_EVENT, ({ payload }) => setView(payload));
    return () => void un.then((f) => f());
  }, []);

  const refresh = useCallback(() => {
    setView((v) => (v ? { ...v, refreshing: true } : v));
    weatherApi.refresh().then(setView, (e) => setError(String(e)));
  }, []);

  return { view, error, refresh };
}
