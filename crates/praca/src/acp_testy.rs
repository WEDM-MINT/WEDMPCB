use super::*;

fn pozwolenie(narzedzie: Value) -> Value {
    odpowiedz_agentowi("session/request_permission", &json!(7), &json!({"toolCall": narzedzie, "options": [
        {"optionId": "tak", "kind": "allow_once"}, {"optionId": "nie", "kind": "reject_once"}]}))["result"]["outcome"].clone()
}

/// #74: zgode dostaja tylko narzedzia WEDMPCB, takze gdy polecenie ma "wedmpcb" w tresci.
#[test]
fn zgoda_tylko_dla_wlasnych_narzedzi() {
    assert_eq!(pozwolenie(json!({"name": "wedmpcb_przesun", "kind": "other"}))["optionId"], "tak");
    assert_eq!(pozwolenie(json!({"title": "mcp__wedmpcb__stan"}))["optionId"], "tak");
    for zle in [json!({"name": "shell", "title": "wedmpcb_stan"}), json!({"title": "rm wedmpcb_stan"}), json!({"title": "wedmpcb_x; rm a"}),
                json!({"title": "wedmpcb_stan", "kind": "execute"}), json!({}), json!({"toolCallId": "c1"})] {
        assert_eq!(pozwolenie(zle.clone())["optionId"], "nie", "{zle}");
    }
    let bez_opcji = odpowiedz_agentowi("session/request_permission", &json!(1), &json!({"toolCall": {"title": "shell"}}));
    assert_eq!(bez_opcji["result"]["outcome"]["outcome"], "cancelled");
    assert!(odpowiedz_agentowi("terminal/create", &json!(1), &json!({}))["error"].is_object());
}

#[test]
fn opencode_ma_zakaz_wszystkiego_poza_wedmpcb() {
    let s = srodowisko("opencode");
    let v: Value = serde_json::from_str(&s[0].1).unwrap();
    // u OpenCode wygrywa ostatnia pasujaca regula, wiec zakaz musi byc pierwszy
    assert_eq!((v["permissions"][0]["action"].as_str(), v["permissions"][0]["effect"].as_str()), (Some("*"), Some("deny")));
    assert_eq!(v["permissions"][1]["action"], "wedmpcb_*");
}

#[test]
fn modele_plaskie_i_w_grupach() {
    let s = json!({"configOptions": [{"id": "mode", "category": "mode"}, {"id": "m", "category": "model", "currentValue": "a/1", "options": [
        {"value": "a/1", "name": "Jeden"}, {"group": "b", "name": "B", "options": [{"value": "b/2", "name": "Dwa"}]}]}]});
    let (l, b) = modele_z(&s);
    assert_eq!(l, vec![("a/1".to_string(), "Jeden".to_string()), ("b/2".to_string(), "Dwa".to_string())]);
    assert_eq!((b.as_str(), id_modelu(&s).as_str()), ("a/1", "m"));
    assert!(modele_z(&json!({})).0.is_empty());
}

#[test]
fn obrazy_zamieniane_na_postac_acp() {
    let t = [json!({"type": "text", "text": "a"}), json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "QQ=="}})];
    assert_eq!(bloki(&t, true)[1], json!({"type": "image", "mimeType": "image/png", "data": "QQ=="}));
    assert_eq!(bloki(&t, false)[1]["type"], "text");
}

/// Udawany agent (skrypt sh): odpowiada na kolejne wiadomosci i prosi o zgode na polecenie systemowe.
fn udawany(ostatnie: &str) -> Command {
    let mut c = Command::new("sh");
    c.arg("-c").arg(format!(r#"
read l; echo 'komunikat startowy'; echo '{{"id":1,"result":{{"protocolVersion":1,"agentCapabilities":{{}}}}}}'
read l; echo '{{"id":2,"result":{{"sessionId":"s1"}}}}'
read l
echo '{{"method":"session/update","params":{{"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"Zmie"}}}}}}}}'
echo '{{"method":"session/update","params":{{"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"niam."}}}}}}}}'
echo '{{"method":"session/update","params":{{"update":{{"sessionUpdate":"tool_call","toolCallId":"c","title":"wedmpcb_przesun"}}}}}}'
echo '{{"id":"z","method":"session/request_permission","params":{{"toolCall":{{"title":"shell"}},"options":[{{"optionId":"nie","kind":"reject_once"}}]}}}}'
read l; case "$l" in *'"optionId":"nie"'*) ;; *) echo 'blad zgody' >&2; exit 1;; esac
{ostatnie}
"#));
    c
}

fn praca(ostatnie: &str) -> (Result<(), String>, Przebieg) {
    let stan = Wspolny::default();
    let p = Path::new("/tmp");
    let w = pracuj(&stan, udawany(ostatnie), "", None, p, p, p, |nowa| { assert!(nowa); Ok(vec![json!({"type": "text", "text": "x"})]) });
    let s = std::mem::take(&mut *stan.lock().unwrap());
    (w, s)
}

#[test]
fn cala_rozmowa_trafia_do_okna() {
    let (w, s) = praca(r#"echo '{"id":3,"result":{"stopReason":"end_turn"}}'"#);
    assert_eq!(w, Ok(()));
    assert_eq!(s.dziennik, vec!["Zmieniam.", "· przestawia części"]);
    assert_eq!((s.sesja.as_deref(), s.kroki), (Some("s1"), 1));
}

#[test]
fn bledy_agenta_sa_czytelne() {
    let (w, _) = praca(r#"echo '{"id":3,"error":{"code":-32000,"message":"Authentication required"}}'"#);
    assert!(w.unwrap_err().contains("Dodaj konto"));
    let (w, _) = praca("echo 'brak sieci' >&2; exit 1");
    assert!(w.unwrap_err().contains("brak sieci"));
    assert!(Klient::start(Command::new("/nie/ma/takiego")).is_err());
}
