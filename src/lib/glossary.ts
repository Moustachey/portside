// Plain-English meanings for words people meet in Portside.
export const GLOSSARY: Record<string, string> = {
  container:
    "A running program in Docker, such as a site's web server or database. DDEV makes them when a site starts and removes them when it stops.",
  volume: "Stored data in Docker that outlives containers. A site's database lives in one, so it's kept while the site is stopped.",
  snapshot: "A saved copy of a site's database at one moment. Restore it to go back to exactly that point.",
  docroot: "The web folder: the folder inside your site that the web server shows to browsers (for example public or web).",
  ddev: "The free, open-source tool Portside uses to run your sites in Docker. Everything Portside does is plain DDEV underneath.",
  docker: "The engine that runs each site's web server and database in containers, so they don't clash with anything on your computer.",
  "add-on": "An extra service for a site, such as Redis or a database admin page, installed into the site's .ddev folder.",
  hosts: "A system file that tells your computer which addresses (like my-site.local) point at itself.",
  mutagen: "A faster way to share a site's files with Docker on Mac and Windows. Your files stay in your folder.",
  ssh: "A secure way to sign in to a server and run commands or copy files, using a key instead of a password.",
};
