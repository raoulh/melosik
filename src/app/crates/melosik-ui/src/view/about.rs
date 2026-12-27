//! About and the pages under it: the versions, the network in use, the licences.

use melosik_core::{AUTHOR, PROJECT};
use slint::{ModelRc, VecModel};

use super::Model;
use crate::licences::{LICENCES, lines};
use crate::text::Label;
use crate::{AboutData, AboutLine, InfoData, InfoPair, LicenceRow, LicenceText, LicencesData};

impl Model {
    pub fn about_view(&self) -> AboutData {
        let lang = self.lang;
        let line = |text: String, dim| AboutLine {
            text: text.into(),
            dim,
        };
        let mut said = Vec::new();
        if let Some(about) = &self.about {
            said.push(line(lang.application(&about.app), false));
            said.extend(about.system.as_ref().map(|v| line(lang.system(v), false)));
            if !about.kernel.is_empty() {
                said.push(line(about.kernel.clone(), true));
            }
        }
        said.push(line(lang.by(AUTHOR), true));
        let address = self.network.in_use().and_then(|used| used.address);
        AboutData {
            title: lang.label(Label::About).into(),
            name: "Melosik".into(),
            lines: ModelRc::new(VecModel::from(said)),
            project: PROJECT.into(),
            network: lang.label(Label::Network).into(),
            network_sub: address.map(|a| a.to_string()).unwrap_or_default().into(),
            licences: lang.label(Label::Licences).into(),
            licences_sub: lang.label(Label::LicencesHint).into(),
        }
    }

    pub fn info_view(&self) -> InfoData {
        let lang = self.lang;
        let mut pairs = Vec::new();
        let pair = |key, value: Option<String>| {
            value.filter(|v| !v.is_empty()).map(|value| InfoPair {
                key: lang.label(key).into(),
                value: value.into(),
                ..Default::default()
            })
        };
        // As it is printed on a box or shown by a router.
        let mac = |mac: melosik_core::Mac| mac.to_string().to_uppercase();
        if let Some(used) = self.network.in_use() {
            pairs.extend(pair(Label::WifiName, used.wifi));
            let address = used.address.map(|a| a.to_string());
            pairs.extend(pair(Label::IpAddress, address));
            pairs.extend(pair(Label::MacAddress, used.mac.map(mac)));
            let server = self.settings.server.as_ref().and_then(|server| {
                let host = pair(Label::MusicServer, Some(server.host.clone()))?;
                let port = lang.port_suffix(server.port).into();
                Some(InfoPair { port, ..host })
            });
            pairs.extend(server);
        } else {
            let not_connected = lang.label(Label::NotConnected).to_string();
            pairs.extend(pair(Label::Network, Some(not_connected)));
            let player = self.about.as_ref().map(|a| mac(a.player_mac));
            pairs.extend(pair(Label::MacAddress, player));
        }
        let name = self.settings.player_name.clone();
        pairs.extend(pair(Label::PlayerNameHint, Some(name)));
        InfoData {
            title: lang.label(Label::Network).into(),
            pairs: ModelRc::new(VecModel::from(pairs)),
        }
    }

    pub fn licences_view(&self) -> LicencesData {
        let rows = LICENCES.iter().map(|l| LicenceRow {
            name: l.name(self.lang).into(),
            licence: l.licence.into(),
        });
        LicencesData {
            title: self.lang.label(Label::Licences).into(),
            rows: ModelRc::new(rows.collect::<VecModel<_>>()),
        }
    }

    /// The text of a row of the list. Cuts the whole text: only when its page opens.
    pub fn licence_text(&self, row: usize) -> Option<LicenceText> {
        LICENCES.get(row).map(|l| LicenceText {
            title: l.name(self.lang).into(),
            lines: ModelRc::new(VecModel::from(lines(l.text))),
        })
    }
}
