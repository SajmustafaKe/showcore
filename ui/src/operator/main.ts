import "../lib/tokens.css";
import { mount } from "svelte";
import Operator from "./Operator.svelte";

export default mount(Operator, { target: document.getElementById("app")! });
