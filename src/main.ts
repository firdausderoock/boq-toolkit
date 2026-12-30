import { mount } from 'svelte';
import App from './App.svelte';
import { bridge } from './bridge';
import './style.css';

mount(App, { target: document.getElementById('app')!, props: { api: bridge } });
