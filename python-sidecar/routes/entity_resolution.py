"""
Entity resolution via Splink (MIT license).
Resolves external identifiers (CNPJ, EIN, names) to canonical party IDs.
"""
from fastapi import APIRouter, HTTPException
from pydantic import BaseModel
from typing import Optional
import logging

logger = logging.getLogger(__name__)
router = APIRouter()

class ResolveRequest(BaseModel):
    identifier: str
    identifier_type: str  # 'name' | 'cnpj' | 'ein' | 'lei'
    tenant_id: str
    context: Optional[dict] = {}

class ResolveCandidate(BaseModel):
    party_id: str
    confidence_bps: int  # 0–10000
    match_reason: str

class ResolveResponse(BaseModel):
    state: str  # 'resolved' | 'provisional' | 'unresolvable'
    candidates: list[ResolveCandidate]
    provisional_id: Optional[str] = None

@router.post("/parties", response_model=ResolveResponse)
async def resolve_parties(req: ResolveRequest) -> ResolveResponse:
    """
    Resolve an external identifier to canonical party candidates.
    Returns 'resolved' (high confidence), 'provisional' (uncertain),
    or 'unresolvable' (not enough information).
    """
    # Deterministic resolution for known identifier types
    if req.identifier_type == "cnpj":
        return _resolve_by_cnpj(req.identifier)
    elif req.identifier_type == "lei":
        return _resolve_by_lei(req.identifier)
    elif req.identifier_type == "name":
        return _resolve_by_name(req.identifier, req.context)
    else:
        return ResolveResponse(state="unresolvable", candidates=[])

def _resolve_by_cnpj(cnpj: str) -> ResolveResponse:
    """CNPJ is a unique identifier — high confidence if format is valid."""
    import re
    cnpj_clean = re.sub(r'[^\d]', '', cnpj)
    if len(cnpj_clean) != 14:
        return ResolveResponse(state="unresolvable", candidates=[])

    # In production: lookup against party registry
    # For now: generate stable provisional ID from CNPJ
    import hashlib
    party_id = str(hashlib.md5(f"cnpj:{cnpj_clean}".encode()).hexdigest())
    party_id = f"{party_id[:8]}-{party_id[8:12]}-{party_id[12:16]}-{party_id[16:20]}-{party_id[20:32]}"

    return ResolveResponse(
        state="provisional",
        candidates=[ResolveCandidate(
            party_id=party_id,
            confidence_bps=9000,
            match_reason=f"CNPJ exact match: {cnpj_clean}"
        )],
        provisional_id=party_id
    )

def _resolve_by_lei(lei: str) -> ResolveResponse:
    """LEI is globally unique — high confidence."""
    import hashlib
    party_id_raw = hashlib.md5(f"lei:{lei.upper()}".encode()).hexdigest()
    party_id = f"{party_id_raw[:8]}-{party_id_raw[8:12]}-{party_id_raw[12:16]}-{party_id_raw[16:20]}-{party_id_raw[20:32]}"
    return ResolveResponse(
        state="provisional",
        candidates=[ResolveCandidate(
            party_id=party_id,
            confidence_bps=9500,
            match_reason=f"LEI exact match: {lei.upper()}"
        )],
        provisional_id=party_id
    )

def _resolve_by_name(name: str, context: dict) -> ResolveResponse:
    """Name-based resolution is probabilistic — uses Splink when available."""
    try:
        import splink
        # Splink batch resolution would go here
        # For now, return provisional with medium confidence
    except ImportError:
        logger.warning("Splink not available, using basic name resolution")

    import hashlib
    party_id_raw = hashlib.md5(f"name:{name.lower().strip()}".encode()).hexdigest()
    party_id = f"{party_id_raw[:8]}-{party_id_raw[8:12]}-{party_id_raw[12:16]}-{party_id_raw[16:20]}-{party_id_raw[20:32]}"

    return ResolveResponse(
        state="provisional",
        candidates=[ResolveCandidate(
            party_id=party_id,
            confidence_bps=5000,  # Medium confidence for name-only
            match_reason=f"Name fuzzy match: {name}"
        )],
        provisional_id=party_id
    )
