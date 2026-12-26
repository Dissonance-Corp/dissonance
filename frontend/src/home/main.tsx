// The site's front page (domain root): its own small entry, without the app's router or session.
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import HomePage from '@/pages/HomePage'
import '../index.css'
import { i18nReady } from '../i18n'

void i18nReady.then(() =>
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <HomePage />
    </StrictMode>,
  ),
)
