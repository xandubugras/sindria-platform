import pytest
from fastapi.testclient import TestClient
from main import app

client = TestClient(app)

def test_health():
    resp = client.get("/health")
    assert resp.status_code == 200
    assert resp.json()["status"] == "ok"

def test_resolve_valid_cnpj():
    resp = client.post("/resolve/parties", json={
        "identifier": "11.222.333/0001-44",
        "identifier_type": "cnpj",
        "tenant_id": "test-tenant"
    })
    assert resp.status_code == 200
    data = resp.json()
    assert data["state"] in ["resolved", "provisional"]
    assert len(data["candidates"]) > 0
    assert data["candidates"][0]["confidence_bps"] > 0

def test_resolve_invalid_cnpj_returns_unresolvable():
    resp = client.post("/resolve/parties", json={
        "identifier": "123",  # invalid length
        "identifier_type": "cnpj",
        "tenant_id": "test-tenant"
    })
    assert resp.status_code == 200
    assert resp.json()["state"] == "unresolvable"

def test_resolve_lei():
    resp = client.post("/resolve/parties", json={
        "identifier": "7LTWFZYICNSX8D621K86",
        "identifier_type": "lei",
        "tenant_id": "test-tenant"
    })
    assert resp.status_code == 200
    data = resp.json()
    assert data["state"] in ["resolved", "provisional"]
    assert data["candidates"][0]["confidence_bps"] >= 9000  # LEI is high confidence

def test_same_cnpj_gives_same_party_id():
    """Idempotency: same CNPJ must resolve to same party ID."""
    cnpj = "11.222.333/0001-44"
    resp1 = client.post("/resolve/parties", json={"identifier": cnpj, "identifier_type": "cnpj", "tenant_id": "t1"})
    resp2 = client.post("/resolve/parties", json={"identifier": cnpj, "identifier_type": "cnpj", "tenant_id": "t1"})
    assert resp1.json()["provisional_id"] == resp2.json()["provisional_id"]

def test_bond_cash_flows():
    resp = client.post("/price/bond/cashflows", json={
        "face_value": 100000000,  # BRL 1M in minor units
        "coupon_rate_bps": 1000,   # 10%
        "settlement_date": "2026-01-01",
        "maturity_date": "2031-01-01",
        "frequency": 2
    })
    assert resp.status_code == 200
    data = resp.json()
    assert data["face_value_minor"] == 100000000
    assert len(data["cash_flows"]) > 0

def test_list_exchanges():
    resp = client.get("/exchange/exchanges")
    assert resp.status_code == 200
    data = resp.json()
    assert "exchanges" in data
    assert len(data["exchanges"]) > 0
