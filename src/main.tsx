import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { startStar } from "./star";
import Splash from "./Splash";
import "./styles.css";

startStar();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Splash />
    <App />
  </StrictMode>,
);
