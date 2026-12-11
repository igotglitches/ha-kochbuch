import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';

// embedded in Home Assistant (ingress iframe)? Cross-origin access to top may throw.
let inHA = true;
try {
  inHA = window.self !== window.top;
} catch {
  inHA = true;
}
document.documentElement.classList.toggle('in-ha', inHA);

mount(App, { target: document.getElementById('app') });
