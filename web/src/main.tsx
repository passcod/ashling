import { render } from "@solidjs/web";
import { App } from "./App.js";
import { Session } from "./session.js";
import "./styles.css";

const root = document.getElementById("root")!;
Session.open().then(
  (session) => render(() => <App session={session} />, root),
  (error: unknown) => {
    root.textContent = `Ashling couldn't open the document: ${String(error)}`;
  },
);
