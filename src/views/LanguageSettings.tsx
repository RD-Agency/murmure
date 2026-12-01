// SPDX-License-Identifier: AGPL-3.0-or-later
// Langue parlée, ponctuation, vocabulaire et corrections : séparés des réglages de l'application.
import { Group, Row, Section } from "../components/Card";
import { CorrectionSettings } from "../components/HistorySettings";
import { IconBook, IconGlobe } from "../components/Icons";
import { PageHeader } from "../components/PageHeader";
import { PunctuationSettings } from "../components/PunctuationSettings";
import { SaveIndicator } from "../components/SaveIndicator";
import { Select } from "../components/Select";
import { Switch } from "../components/Switch";
import { LANGUAGES } from "../lib/format";
import { useApp } from "../store";

export function LanguageSettings() {
  const settings = useApp((s) => s.settings)!;
  const update = useApp((s) => s.updateSettings);

  return (
    <div className="flex h-full flex-col">
      <PageHeader title="Langue" subtitle="Langue parlée, ponctuation et vocabulaire. Enregistré automatiquement." right={<SaveIndicator />} />
      <div className="flex-1 overflow-y-auto px-10 pb-16">
        <div className="mx-auto grid max-w-[760px] gap-9">
          <Section id="langue" title="Langue et vocabulaire" icon={<IconGlobe size={15} />}>
            <Group>
              <Row
                label="Langue parlée"
                htmlFor="language"
                description="Fixer la langue est plus rapide et plus fiable que la détection automatique."
              >
                <Select id="language" value={settings.language} onChange={(e) => update({ language: e.target.value })} className="w-[210px]">
                  {LANGUAGES.map((l) => (
                    <option key={l.code} value={l.code}>
                      {l.label}
                    </option>
                  ))}
                </Select>
              </Row>
              {(settings.language === "fr" || settings.language === "auto") && (
                <Row
                  label="Ponctuation dictée"
                  htmlFor="spoken-punctuation"
                  description="Dites « virgule », « point », « point à la ligne », « deux points », « ouvrez les guillemets »… : Murmure écrit le signe."
                >
                  <Switch
                    id="spoken-punctuation"
                    label="Ponctuation dictée"
                    checked={settings.spoken_punctuation}
                    onChange={(spoken_punctuation) => update({ spoken_punctuation })}
                  />
                </Row>
              )}
              {settings.spoken_punctuation && (settings.language === "fr" || settings.language === "auto") && <PunctuationSettings />}
              <Row
                label="Textes courts"
                htmlFor="short-text"
                description="Pour trois mots ou moins, pas de point final ni de majuscule en tête : pratique pour un nom, une réponse brève ou une recherche."
              >
                <Switch
                  id="short-text"
                  label="Textes courts"
                  checked={settings.short_text_plain}
                  onChange={(short_text_plain) => update({ short_text_plain })}
                />
              </Row>
              <div className="px-4 py-3.5">
                <label htmlFor="initial-prompt" className="flex items-center gap-1.5 text-[13px] font-medium text-fg">
                  <IconBook size={14} className="text-subtle" /> Vocabulaire
                </label>
                <p className="mt-0.5 mb-2.5 text-[12.5px] text-muted">
                  Noms propres, jargon, sigles : quelques mots ou une phrase dans le style souhaité aident Whisper à les orthographier.
                </p>
                <textarea
                  id="initial-prompt"
                  rows={3}
                  className="field resize-none leading-relaxed"
                  placeholder="Ex. : Murmure, Kubernetes, Mme Lefèvre, RGPD, SIRET."
                  value={settings.initial_prompt}
                  onChange={(e) => update({ initial_prompt: e.target.value }, 600)}
                />
              </div>
              <CorrectionSettings />
            </Group>
          </Section>

        </div>
      </div>
    </div>
  );
}
