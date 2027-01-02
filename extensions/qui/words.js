// Everything it says. The English text is the key.
import { about } from "smooth";

const FRENCH = {
  "{} torrent|{} torrents": "{} torrent|{} torrents",
  "{} with an error|{} with errors": "{} en erreur|{} en erreur",
  "{} seed|{} seeds": "{} source|{} sources",
  "{} peer|{} peers": "{} pair|{} pairs",
  "{} sent": "{} envoyés",
  "{} left": "encore {}",
  Connect: "Connecter",
  Offline: "Hors ligne",
  Download: "Téléchargement",
  Upload: "Envoi",
  Downloads: "Téléchargements",
  Uploads: "Envois",
  Ratio: "Ratio",
  Session: "Session",
  Total: "Total",
  "Open qui": "Ouvrir qui",
  "Try again": "Réessayer",
  "Nothing is coming in": "Aucun téléchargement en cours",
  "Nothing is going out": "Aucun envoi en cours",
  "Does not answer": "Ne répond pas",
  "Not connected": "Non connecté",
  "Enter the address of qui and an API key in the settings of Smooth, on the page Extensions.": "Saisissez l'adresse de qui et une clé API dans les paramètres de Smooth, page Extensions.",
  "No numbers from qui": "Aucune donnée de qui",
  "The address has to start with https://.": "L'adresse doit commencer par https://.",
  "That is not an API key.": "Ce n'est pas une clé API.",
  "Nobody answers at this address, or Windows does not trust its certificate.": "Personne ne répond à cette adresse, ou Windows ne fait pas confiance à son certificat.",
  "The API key was refused.": "La clé API a été refusée.",
  "The API key may not read enough.": "La clé API n'a pas les droits de lecture nécessaires.",
  "The host asks for a password of its own before qui, and this extension cannot give it.": "L'hébergeur demande son propre mot de passe avant qui, et cette extension ne peut pas le donner.",
  "Something else answers there. Check the address, or whether the host has a login page of its own before qui.": "Autre chose que qui répond à cette adresse. Vérifiez-la, ou si l'hébergeur affiche sa propre page de connexion avant qui.",
  "qui has no active instance, or none of this name.": "qui n'a aucune instance active, ou aucune de ce nom.",
  "qui does not reach qBittorrent.": "qui n'arrive pas à joindre qBittorrent.",
  "qui answered with error {}.": "qui a répondu par l'erreur {}.",
  KB: "Ko",
  MB: "Mo",
  GB: "Go",
  TB: "To",
  d: "j",
  m: "min",
};
const french = () => about.locale.toLowerCase().startsWith("fr");

export const tr = (text, value) => {
  const t = (french() && FRENCH[text]) || text;
  return value === undefined ? t : t.replace("{}", value);
};
export const plural = (n, both) => {
  const [one, many] = tr(both).split("|");
  return (n === 1 || (french() && n === 0) ? one : many).replace("{}", n);
};
const comma = (s) => (french() ? s.replace(".", ",") : s);

export const bytes = (n) => {
  const [v, unit] = n >= 1e12 ? [n / 2 ** 40, "TB"] : n >= 1e9 ? [n / 2 ** 30, "GB"] : n >= 1e6 ? [n / 2 ** 20, "MB"] : [n / 1024, "KB"];
  const s = v >= 100 || unit === "KB" ? v.toFixed(0) : v.toFixed(1).replace(".0", "");
  return `${comma(s)} ${tr(unit)}`;
};
export const speed = (n) => `${bytes(n)}/s`;
/** `null` where nothing was received yet. */
export const ratio = (v) => (v === null ? "–" : comma(v.toFixed(v >= 100 ? 0 : 2)));
export const percent = (v) => `${Math.floor(v * 100)}${french() ? " " : ""}%`;
export const span = (seconds) => {
  if (seconds < 60) return `${seconds}s`;
  const m = Math.round(seconds / 60);
  if (m >= 1440) return `${Math.floor(m / 1440)}${tr("d")} ${Math.floor(m / 60) % 24}h`;
  if (m >= 60) return `${Math.floor(m / 60)}h ${m % 60}${tr("m")}`;
  return `${m}${french() ? " " : ""}${tr("m")}`;
};
