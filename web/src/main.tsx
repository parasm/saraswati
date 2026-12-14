import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { initToken } from './lib/api';
import { appStore, applyUi } from './lib/app';
import './styles/tokens.css';
import './styles/base.css';
import './styles/shell.css';
import './styles/chat.css';
import './styles/screens.css';
import './styles/lab.css';
import './styles/studio.css';
import './styles/guide.css';
import './styles/phone.css';

// Before the first paint: pick up the token from the address, and apply the remembered look so
// the page does not flash at the wrong scale.
initToken();
applyUi(appStore.get().ui);

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
