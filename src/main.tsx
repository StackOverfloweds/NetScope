import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { createHashRouter } from "react-router";
import { App } from "./App";
import "./index.css";
import { routes } from "./routes";

// Everything comes from the local backend, so browser online/offline state must not pause requests.
const client = new QueryClient({
  defaultOptions: {
    queries: { networkMode: "always", retry: false, refetchOnWindowFocus: false },
    mutations: { networkMode: "always" },
  },
});

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <QueryClientProvider client={client}>
      <App router={createHashRouter(routes)} />
    </QueryClientProvider>
  </StrictMode>,
);
