from fastapi.testclient import TestClient
from services.app import app

client = TestClient(app)


def test_health():
    r = client.get("/health")
    assert r.status_code == 200
    assert r.json()["status"] == "ok"


def test_wilson_ci():
    r = client.post("/analytics/wilson-ci", json={"successes": 45, "trials": 1000})
    assert r.status_code == 200
    data = r.json()
    assert data["valid"] is True
    assert 0.03 < data["lower"] < data["upper"] < 0.07


def test_learning_tiers():
    r = client.get("/learning/tiers")
    assert r.status_code == 200
    assert len(r.json()["tiers"]) == 6
    assert r.json()["claude_distillation_forbidden"] is True
