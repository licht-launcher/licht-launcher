import { SetupScreen } from "@installer/features/setup/setup-screen";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles.css";

const root = document.getElementById("root");
if (root === null) {
  throw new Error("The installer page has no root element");
}

createRoot(root).render(
  <StrictMode>
    <QueryClientProvider client={new QueryClient()}>
      <SetupScreen />
    </QueryClientProvider>
  </StrictMode>,
);
