// SPDX-License-Identifier: MIT
// Copyright (c) 2025 Tx-wat Contributors

import { Address, Contract, Scval, XdrValue } from '@stellar/stellar-sdk';

/// Metadata stored for every registered watcher. `expires_at` is null when the
/// authorization never expires; `renew_watcher(..., null)` clears it.
export type WatcherInfo = {
  address: string;
  label: string;
  registered_at: bigint;
  registered_by: string;
  expires_at: bigint | null;
};

export interface Client {
  // Admin lifecycle
  initialize({ admin }: { admin: string }): Promise<void>;
  is_initialized(): Promise<boolean>;
  get_admins(): Promise<string[]>;
  get_admin(): Promise<string>;
  is_admin({ address }: { address: string }): Promise<boolean>;
  add_admin({ caller, new_admin }: { caller: string; new_admin: string }): Promise<void>;
  remove_admin({ caller, target_admin }: { caller: string; target_admin: string }): Promise<void>;
  transfer_admin({ admin, new_admin }: { admin: string; new_admin: string }): Promise<void>;

  // Circuit breaker
  set_paused({ admin, paused }: { admin: string; paused: boolean }): Promise<void>;
  is_paused(): Promise<boolean>;

  // Watcher registration
  register_watcher({
    admin,
    watcher,
    expires_at,
    label,
  }: {
    admin: string;
    watcher: string;
    expires_at?: bigint;
    label?: string;
  }): Promise<void>;
  batch_register_watchers({ admin, watchers }: { admin: string; watchers: string[] }): Promise<number>;
  renew_watcher({ admin, watcher, new_expiry }: { admin: string; watcher: string; new_expiry?: bigint }): Promise<void>;
  remove_watcher({ admin, watcher }: { admin: string; watcher: string }): Promise<void>;
  batch_remove_watchers({ admin, watchers }: { admin: string; watchers: string[] }): Promise<number>;
  replace_watcher({ admin, old_watcher, new_watcher }: { admin: string; old_watcher: string; new_watcher: string }): Promise<void>;
  clear_all_watchers({ admin }: { admin: string }): Promise<void>;

  // Reads
  is_watcher_authorized({ watcher }: { watcher: string }): Promise<boolean>;
  is_watcher_authorized_at({ watcher, at }: { watcher: string; at: bigint }): Promise<boolean>;
  get_all_watchers(): Promise<string[]>;
  get_all_watchers_paginated({ offset, limit }: { offset: number; limit: number }): Promise<string[]>;
  get_watcher_count(): Promise<number>;
  get_watcher_info({ watcher }: { watcher: string }): Promise<WatcherInfo | undefined>;
  get_watcher_registered_at({ watcher }: { watcher: string }): Promise<bigint | undefined>;
}

export class WatcherRegistryClient implements Client {
  readonly contract: Contract;

  constructor(contract: Contract) {
    this.contract = contract;
  }

  async initialize({ admin }: { admin: string }): Promise<void> {
    await this.contract.call('initialize', { admin });
  }

  async is_initialized(): Promise<boolean> {
    const result = await this.contract.call('is_initialized');
    return Boolean(result.result);
  }

  async get_admins(): Promise<string[]> {
    const result = await this.contract.call('get_admins');
    return result.result as string[];
  }

  async get_admin(): Promise<string> {
    const result = await this.contract.call('get_admin');
    return result.result as string;
  }

  async is_admin({ address }: { address: string }): Promise<boolean> {
    const result = await this.contract.call('is_admin', { address });
    return Boolean(result.result);
  }

  async add_admin({ caller, new_admin }: { caller: string; new_admin: string }): Promise<void> {
    await this.contract.call('add_admin', { caller, new_admin });
  }

  async remove_admin({ caller, target_admin }: { caller: string; target_admin: string }): Promise<void> {
    await this.contract.call('remove_admin', { caller, target_admin });
  }

  async transfer_admin({ admin, new_admin }: { admin: string; new_admin: string }): Promise<void> {
    await this.contract.call('transfer_admin', { admin, new_admin });
  }

  async set_paused({ admin, paused }: { admin: string; paused: boolean }): Promise<void> {
    await this.contract.call('set_paused', { admin, paused });
  }

  async is_paused(): Promise<boolean> {
    const result = await this.contract.call('is_paused');
    return Boolean(result.result);
  }

  async register_watcher({
    admin,
    watcher,
    expires_at,
    label,
  }: {
    admin: string;
    watcher: string;
    expires_at?: bigint;
    label?: string;
  }): Promise<void> {
    await this.contract.call('register_watcher', {
      admin,
      watcher,
      expires_at: expires_at ?? null,
      label: label ?? null,
    });
  }

  async batch_register_watchers({ admin, watchers }: { admin: string; watchers: string[] }): Promise<number> {
    const result = await this.contract.call('batch_register_watchers', { admin, watchers });
    return Number(result.result);
  }

  async renew_watcher({ admin, watcher, new_expiry }: { admin: string; watcher: string; new_expiry?: bigint }): Promise<void> {
    await this.contract.call('renew_watcher', { admin, watcher, new_expiry: new_expiry ?? null });
  }

  async remove_watcher({ admin, watcher }: { admin: string; watcher: string }): Promise<void> {
    await this.contract.call('remove_watcher', { admin, watcher });
  }

  async batch_remove_watchers({ admin, watchers }: { admin: string; watchers: string[] }): Promise<number> {
    const result = await this.contract.call('batch_remove_watchers', { admin, watchers });
    return Number(result.result);
  }

  async replace_watcher({ admin, old_watcher, new_watcher }: { admin: string; old_watcher: string; new_watcher: string }): Promise<void> {
    await this.contract.call('replace_watcher', { admin, old_watcher, new_watcher });
  }

  async clear_all_watchers({ admin }: { admin: string }): Promise<void> {
    await this.contract.call('clear_all_watchers', { admin });
  }

  async is_watcher_authorized({ watcher }: { watcher: string }): Promise<boolean> {
    const result = await this.contract.call('is_watcher_authorized', { watcher });
    return Boolean(result.result);
  }

  async is_watcher_authorized_at({ watcher, at }: { watcher: string; at: bigint }): Promise<boolean> {
    const result = await this.contract.call('is_watcher_authorized_at', { watcher, at });
    return Boolean(result.result);
  }

  async get_all_watchers(): Promise<string[]> {
    const result = await this.contract.call('get_all_watchers');
    return result.result as string[];
  }

  async get_all_watchers_paginated({ offset, limit }: { offset: number; limit: number }): Promise<string[]> {
    const result = await this.contract.call('get_all_watchers_paginated', { offset, limit });
    return result.result as string[];
  }

  async get_watcher_count(): Promise<number> {
    const result = await this.contract.call('get_watcher_count');
    return Number(result.result);
  }

  async get_watcher_info({ watcher }: { watcher: string }): Promise<WatcherInfo | undefined> {
    const result = await this.contract.call('get_watcher_info', { watcher });
    const value = result.result;
    if (value === undefined || value === null) {
      return undefined;
    }
    return value as WatcherInfo;
  }

  async get_watcher_registered_at({ watcher }: { watcher: string }): Promise<bigint | undefined> {
    const result = await this.contract.call('get_watcher_registered_at', { watcher });
    const value = result.result;
    return value === undefined || value === null ? undefined : BigInt(value);
  }
}
