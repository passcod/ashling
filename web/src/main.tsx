import { render } from "@solidjs/web";
import { App } from "./App.js";
import { Session } from "./session.js";
import "./styles.css";

const root = document.getElementById("root")!;
const waiting = () => {
  root.textContent = "Ashling is open in another tab. Close it there to carry on here.";
};
Session.open(waiting).then(
  (session) => {
    root.textContent = "";
    render(() => <App session={session} />, root);
  },
  (error: unknown) => {
    root.textContent = `Ashling couldn't open the document: ${String(error)}`;
  },
);
